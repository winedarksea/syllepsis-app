//! Classify an incoming pack note against the book, and decide which resolutions can really be
//! honored for it. A note counts as unchanged (`Update`) only when this pack recorded a baseline
//! for it and every field the import would replace still hashes to that baseline; anything else
//! that already exists needs an explicit user choice, so a local edit is never silently replaced.

use std::path::Path;

use sha2::{Digest, Sha256};

use super::{ImportStatus, NoteResolution};
use crate::app::pack_manifest::BookPackManifest;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::metadata::LockMode;
use crate::model::Note;
use crate::storage::{layout, Book};

/// The note fields an import replaces, and therefore the fields modification detection covers.
/// The prior is not included: it is only set when a note is first created, never on re-import.
pub(super) struct PackTrackedContent<'a> {
    pub title: &'a str,
    pub summary: &'a str,
    pub categories: &'a [String],
    pub body: &'a str,
}

impl<'a> PackTrackedContent<'a> {
    pub fn of_note(note: &'a Note) -> Self {
        PackTrackedContent {
            title: &note.title,
            summary: &note.summary,
            categories: &note.categories,
            body: &note.body,
        }
    }

    /// Length-prefixed so that moving text between fields changes the hash.
    pub fn sha256_hex(&self) -> String {
        let mut hasher = Sha256::new();
        let mut field = |text: &str| {
            hasher.update((text.len() as u64).to_le_bytes());
            hasher.update(text.as_bytes());
        };
        field(self.title);
        field(self.summary);
        field(self.body);
        hasher.update((self.categories.len() as u64).to_le_bytes());
        for category in self.categories {
            hasher.update((category.len() as u64).to_le_bytes());
            hasher.update(category.as_bytes());
        }
        format!("{:x}", hasher.finalize())
    }
}

/// An incoming note's status plus the stored note it collides with (if any).
pub(super) struct IncomingNoteClassification {
    pub status: ImportStatus,
    pub existing: Option<Note>,
}

/// Classify how an incoming note id lands against the book's current state (test convenience:
/// production paths load the manifest once and call [`classify_incoming_note`]).
#[cfg(test)]
pub(super) fn note_import_status(
    book: &Book,
    pack_id: &str,
    raw_id: &str,
) -> CoreResult<ImportStatus> {
    let manifest = BookPackManifest::load(&book.root, pack_id)?;
    Ok(classify_incoming_note(book, &manifest, raw_id)?.status)
}

/// Only a note that does not exist is `New`: an indexed note that fails to parse (or whose id is
/// duplicated) is an error, not an invitation to write over its file.
pub(super) fn classify_incoming_note(
    book: &Book,
    manifest: &BookPackManifest,
    raw_id: &str,
) -> CoreResult<IncomingNoteClassification> {
    let Ok(id) = NoteId::parse(raw_id) else {
        return Ok(IncomingNoteClassification {
            status: ImportStatus::New,
            existing: None,
        });
    };
    let Some(existing) = book.store.read_note_if_exists(&id)? else {
        refuse_unindexed_note_file_for_id(book, &id)?;
        return Ok(IncomingNoteClassification {
            status: ImportStatus::New,
            existing: None,
        });
    };
    // No baseline covers: a re-import of the user's own export, a fork left by a Duplicate
    // resolution, a note owned by another pack, a second device whose synced manifest has not
    // arrived yet, and a note only a manifest conflict copy names (copies are never loaded).
    // None of these is provably unchanged, so they all need an explicit choice (default Skip).
    // So is a baseline whose hash a PIN lock cleared, even after the note is unlocked again.
    // A PIN-locked note's fields are ciphertext and can never match a plaintext baseline. A
    // lifecycle-locked note turns every rewrite into a proposal, so it is never auto-updated.
    let unchanged_since_baseline = !existing.is_pin_locked()
        && !has_lifecycle_lock(&existing)
        && manifest.notes.get(raw_id).is_some_and(|baseline| {
            // A cleared hash (PIN lock scrub) proves nothing: explicit choice, default Skip.
            !baseline.base_tracked_content_sha256.is_empty()
                && baseline.base_tracked_content_sha256
                    == PackTrackedContent::of_note(&existing).sha256_hex()
        });
    let status = if unchanged_since_baseline {
        ImportStatus::Update
    } else {
        ImportStatus::LocallyModified
    };
    Ok(IncomingNoteClassification {
        status,
        existing: Some(existing),
    })
}

/// The resolutions import will honor for a classified note.
pub(super) fn available_resolutions(
    book: &Book,
    manifest: &BookPackManifest,
    raw_id: &str,
    classification: &IncomingNoteClassification,
) -> Vec<NoteResolution> {
    if classification.status != ImportStatus::LocallyModified {
        return Vec::new();
    }
    let pin_locked = classification
        .existing
        .as_ref()
        .is_some_and(Note::is_pin_locked);
    if pin_locked {
        // Overwrite/Merge would write plaintext into the sealed note (it could never be unlocked
        // again) and a Commentary child of a locked note cannot be created without the key.
        return vec![NoteResolution::Skip, NoteResolution::Duplicate];
    }
    if classification
        .existing
        .as_ref()
        .is_some_and(has_lifecycle_lock)
    {
        // Overwrite/Merge would rewrite the body without the lock's delay or fact-check; a
        // Commentary proposal is the path the lock itself prescribes for a rewrite.
        return vec![
            NoteResolution::Skip,
            NoteResolution::Commentary,
            NoteResolution::Duplicate,
        ];
    }
    let mut resolutions = vec![NoteResolution::Skip, NoteResolution::Overwrite];
    if loro_merge_is_possible(book, manifest, raw_id) {
        resolutions.push(NoteResolution::Merge);
    }
    resolutions.extend([NoteResolution::Commentary, NoteResolution::Duplicate]);
    resolutions
}

/// UnlockDelay / FactCheckGate: body rewrites must go through a proposal (as `update_note` does).
pub(super) fn has_lifecycle_lock(note: &Note) -> bool {
    note.metadata.lifecycle.lock != LockMode::None
}

/// The store could not index a file for this id (its frontmatter id is unreadable, or the file
/// appeared after the last scan), so "not found" is not proof of absence: writing a `New` note
/// would overwrite `<id>.md` or leave a second file claiming the id. Refuse until it is repaired.
fn refuse_unindexed_note_file_for_id(book: &Book, id: &NoteId) -> CoreResult<()> {
    let default_path = book.root.join(layout::note_filename(id));
    let ulid = id.ulid().to_ascii_lowercase();
    let unparseable_file_names_this_id =
        book.store
            .unparseable_note_paths()
            .into_iter()
            .find(|relative_path| {
                Path::new(relative_path)
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().to_ascii_lowercase().contains(&ulid))
            });
    if let Some(relative_path) = unparseable_file_names_this_id {
        return Err(CoreError::InvalidBook(format!(
            "note file {relative_path} carries id {id} but its frontmatter cannot be read; \
             repair it before importing this pack note"
        )));
    }
    if default_path.exists() {
        return Err(CoreError::InvalidBook(format!(
            "note file {} exists but is not indexed; refusing to overwrite it",
            default_path.display()
        )));
    }
    Ok(())
}

/// A 3-way merge needs a Loro ancestor snapshot for this note, Loro active now, and a live
/// sidecar that shares at least one op with that ancestor (a missing, unreadable or
/// since-replaced one would make the merge duplicate text, and so would an empty ancestor, e.g.
/// the seed of an empty pack body, which every history trivially "contains").
pub(super) fn loro_merge_is_possible(
    book: &Book,
    manifest: &BookPackManifest,
    raw_id: &str,
) -> bool {
    let Some(baseline) = manifest.notes.get(raw_id).filter(|baseline| {
        !baseline.base_crdt_snapshot_b64.is_empty()
            && baseline.crdt_backend == crate::crdt::LORO_BACKEND
    }) else {
        return false;
    };
    let backend = crate::crdt::select_crdt_backend(&book.config.sync);
    if backend.name() != crate::crdt::LORO_BACKEND {
        return false;
    }
    live_sidecar_shares_history_with_baseline(book, backend.as_ref(), raw_id, baseline)
        .unwrap_or_else(|error| {
            tracing::warn!(note = %crate::log_redaction::loggable(raw_id), error = %crate::log_redaction::loggable(&error), "cannot compare the sidecar with its pack baseline; Merge not offered");
            false
        })
}

fn live_sidecar_shares_history_with_baseline(
    book: &Book,
    backend: &dyn crate::crdt::CrdtBackend,
    raw_id: &str,
    baseline: &crate::app::pack_manifest::NoteBaseline,
) -> CoreResult<bool> {
    use base64::Engine as _;
    let id = NoteId::parse(raw_id)?;
    let sidecar = layout::crdt_sidecar_path(&book.root, &id);
    let live_bytes = match std::fs::read(&sidecar) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    // Read-only comparison: no op is written, so any actor will do (and the device actor file is
    // not created by a mere preview).
    let reader = crate::crdt::ActorId::new("pack-merge-possible-check");
    let Ok(live_doc) = backend.load_document(&reader, &live_bytes) else {
        return Ok(false);
    };
    let baseline_snapshot = base64::engine::general_purpose::STANDARD
        .decode(&baseline.base_crdt_snapshot_b64)
        .map_err(|error| CoreError::InvalidBook(format!("decode pack baseline: {error}")))?;
    live_doc.shares_common_ops_with(&baseline_snapshot)
}
