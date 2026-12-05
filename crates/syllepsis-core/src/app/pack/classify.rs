//! Classify an incoming pack note against the book, and decide which resolutions can really be
//! honored for it. A note counts as unchanged (`Update`) only when this pack recorded a baseline
//! for it and every field the import would replace still hashes to that baseline; anything else
//! that already exists needs an explicit user choice, so a local edit is never silently replaced.

use sha2::{Digest, Sha256};

use super::{ImportStatus, NoteResolution};
use crate::app::pack_manifest::BookPackManifest;
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::model::Note;
use crate::storage::Book;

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
        return Ok(IncomingNoteClassification {
            status: ImportStatus::New,
            existing: None,
        });
    };
    // No baseline covers: a re-import of the user's own export, a fork left by a Duplicate
    // resolution, a note owned by another pack, and a second device (`_packs/` is device-local).
    // None of these is provably unchanged, so they all need an explicit choice (default Skip).
    // A locked note's fields are ciphertext and can never match a plaintext baseline.
    let unchanged_since_baseline = !existing.is_pin_locked()
        && manifest.notes.get(raw_id).is_some_and(|baseline| {
            baseline.base_tracked_content_sha256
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
    let mut resolutions = vec![NoteResolution::Skip, NoteResolution::Overwrite];
    if loro_merge_is_possible(book, manifest, raw_id) {
        resolutions.push(NoteResolution::Merge);
    }
    resolutions.extend([NoteResolution::Commentary, NoteResolution::Duplicate]);
    resolutions
}

/// A 3-way merge needs a Loro ancestor snapshot for this note and Loro active now.
pub(super) fn loro_merge_is_possible(
    book: &Book,
    manifest: &BookPackManifest,
    raw_id: &str,
) -> bool {
    let baseline_is_loro = manifest.notes.get(raw_id).is_some_and(|baseline| {
        !baseline.base_crdt_snapshot_b64.is_empty()
            && baseline.crdt_backend == crate::crdt::LORO_BACKEND
    });
    baseline_is_loro
        && crate::crdt::select_crdt_backend(&book.config.sync).name() == crate::crdt::LORO_BACKEND
}
