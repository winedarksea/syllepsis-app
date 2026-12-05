//! Application command surface for knowledge packs (core-concepts.md): exporting a curated set of
//! notes as a distributable [`Pack`], previewing what an incoming pack would do to the current
//! book (category mapping + per-note status), and importing it with baseline-grounded modification
//! detection and a per-note resolution wizard for locally-modified notes.
//!
//! Framework-agnostic operations over a [`Book`], like the rest of [`crate::app`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::app::pack_manifest::{BookPackManifest, NoteBaseline};
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::metadata::Metadata;
use crate::model::prior::PriorRef;
use crate::model::{
    Category, CommentaryKind, CommentaryMetadata, CommentarySource, Note, ObjectType,
};
use crate::pack::{ExportKind, Pack, PackCommentary, PackManifest, PackNote};
use crate::pinlock::BookKey;
use crate::storage::{layout, write_atomic, Book, NoteStore};

/// How a PIN-locked note is handled when it falls within an export selection (privacy-security.md
/// "PIN-Locked Notes": packs never contain ciphertext).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LockedNoteHandling {
    /// Leave the note out of the pack entirely (default — no session key required).
    #[default]
    Skip,
    /// Decrypt the note and bundle it as plaintext. Requires a verified session key; the
    /// *original* note on disk is untouched, only the pack's copy is plaintext.
    Decrypt,
}

/// What to put in an exported pack: the manifest fields plus the note selection. A note is
/// included if it carries one of `categories` **or** is named directly in `note_ids` (so an author
/// can export "everything tagged #permaculture, plus these three extras"). When `export_all` is
/// true the category/id filters are ignored and every non-deleted note is included.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExportSpec {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub note_ids: Vec<String>,
    #[serde(default)]
    pub export_all: bool,
    /// When true, commentary children of exported notes are bundled into `pack.commentary`.
    /// Default false — commentary is private and off by default.
    #[serde(default)]
    pub include_commentary: bool,
    /// How to handle PIN-locked notes that fall within the selection.
    #[serde(default)]
    pub locked_note_handling: LockedNoteHandling,
}

/// Assemble (but do not write) a pack from the book per `spec`. Pending-deletion notes are never
/// exported; the categories the selected notes use are bundled so the import side can recreate them.
/// When `spec.export_all` is true all non-deleted notes are included and `export_kind` is set to
/// `Book`; otherwise the category/id filter applies and `export_kind` is `Pack`.
///
/// PIN-locked notes never carry ciphertext into a pack. Use [`build_pack_with_key`] to control
/// `spec.locked_note_handling` and learn how many locked notes were skipped; this convenience
/// wrapper always skips them (no session key available).
pub fn build_pack(book: &Book, spec: &ExportSpec) -> CoreResult<Pack> {
    Ok(build_pack_with_key(book, spec, None)?.0)
}

/// Like [`build_pack`], but returns the number of PIN-locked notes that were skipped (for the
/// export UI's "skipped N locked notes" message) and accepts a session `key` so
/// `spec.locked_note_handling == Decrypt` can actually decrypt them into the pack's plaintext
/// copy. Errors if `Decrypt` is requested for a note but no key (or a key for the wrong book PIN)
/// is supplied — the caller should have already prompted for an unlock.
pub fn build_pack_with_key(
    book: &Book,
    spec: &ExportSpec,
    key: Option<&BookKey>,
) -> CoreResult<(Pack, usize)> {
    let all_notes: Vec<Note> = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|note| note.object_type != ObjectType::Commentary)
        .collect();

    let matched: Vec<Note> = if spec.export_all {
        all_notes
            .into_iter()
            .filter(|n| n.metadata.lifecycle.marked_for_deletion_at.is_none())
            .collect()
    } else {
        let wanted_categories: BTreeSet<&str> =
            spec.categories.iter().map(String::as_str).collect();
        let wanted_ids: BTreeSet<&str> = spec.note_ids.iter().map(String::as_str).collect();
        all_notes
            .into_iter()
            .filter(|n| {
                n.metadata.lifecycle.marked_for_deletion_at.is_none()
                    && (wanted_ids.contains(n.id.to_string().as_str())
                        || n.categories
                            .iter()
                            .any(|c| wanted_categories.contains(c.as_str())))
            })
            .collect()
    };

    // Packs never contain ciphertext: a locked note is either dropped or decrypted here, before
    // anything downstream (category usage, priors, the pack notes themselves) sees it.
    let mut skipped_locked = 0usize;
    let mut selected: Vec<Note> = Vec::with_capacity(matched.len());
    for note in matched {
        if !note.is_pin_locked() {
            selected.push(note);
            continue;
        }
        match spec.locked_note_handling {
            LockedNoteHandling::Skip => skipped_locked += 1,
            LockedNoteHandling::Decrypt => {
                let key = key.ok_or_else(|| {
                    CoreError::PinLock(
                        "a session key is required to decrypt locked notes for export".to_string(),
                    )
                })?;
                selected.push(crate::pinlock::decrypt_note(&note, key)?);
            }
        }
    }

    let selected_ids: BTreeSet<String> = selected.iter().map(|n| n.id.to_string()).collect();

    let used: BTreeSet<String> = selected
        .iter()
        .flat_map(|n| n.categories.iter().cloned())
        .collect();
    let categories: Vec<Category> = book
        .store
        .categories()?
        .into_iter()
        .filter(|c| used.contains(&c.name))
        .collect();

    let export_kind = if spec.export_all {
        ExportKind::Book
    } else {
        ExportKind::Pack
    };

    // Build PackNotes with refined priors (kept only when the target is also in the pack).
    let notes: Vec<PackNote> = selected
        .iter()
        .map(|note| {
            let mut pn = PackNote::from_note(note);
            pn.prior = note.prior.as_ref().and_then(|edge| {
                let keep = match &edge.target {
                    PriorRef::Note(target_id) => selected_ids.contains(&target_id.to_string()),
                    PriorRef::Category(name) => used.contains(name),
                };
                if keep {
                    Some(edge.clone())
                } else {
                    None
                }
            });
            pn
        })
        .collect();

    let mut pack = Pack::new(
        PackManifest {
            id: spec.id.clone(),
            name: spec.name.clone(),
            version: spec.version.clone(),
            description: spec.description.clone(),
            export_kind,
        },
        notes,
        categories,
    );

    // Optionally bundle commentary children of exported notes.
    if spec.include_commentary {
        let parent_ids = &selected_ids;
        for commentary_note in book.read_all_commentary_notes()? {
            let Some(meta) = &commentary_note.commentary else {
                continue;
            };
            if !parent_ids.contains(&meta.parent_note_id.to_string()) {
                continue;
            }
            if commentary_note
                .metadata
                .lifecycle
                .marked_for_deletion_at
                .is_some()
            {
                continue;
            }
            pack.commentary.push(PackCommentary {
                id: commentary_note.id.to_string(),
                title: commentary_note.title.clone(),
                body: commentary_note.body.clone(),
                commentary: meta.clone(),
            });
        }
    }

    Ok((pack, skipped_locked))
}

/// Build a pack and write it to `path`, returning its manifest for a confirmation toast.
pub fn export_pack(book: &Book, spec: &ExportSpec, path: &Path) -> CoreResult<PackManifest> {
    let pack = build_pack(book, spec)?;
    pack.write_to(path)?;
    Ok(pack.manifest)
}

/// Like [`export_pack`] but threads a session key through to [`build_pack_with_key`] (needed when
/// `spec.locked_note_handling == Decrypt`) and reports how many locked notes were skipped.
pub fn export_pack_with_key(
    book: &Book,
    spec: &ExportSpec,
    path: &Path,
    key: Option<&BookKey>,
) -> CoreResult<(PackManifest, usize)> {
    let (pack, skipped_locked) = build_pack_with_key(book, spec, key)?;
    pack.write_to(path)?;
    Ok((pack.manifest, skipped_locked))
}

/// Read a pack file from disk (the import UI's first step).
pub fn read_pack(path: &Path) -> CoreResult<Pack> {
    Pack::read_from(path)
}

/// What importing one note would do, so the user can deselect before committing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportStatus {
    /// Not present in the book — a fresh add.
    New,
    /// Present from a previous import and unchanged locally — will be overwritten with this version.
    Update,
    /// Present and edited locally — requires an explicit resolution from the user.
    LocallyModified,
}

/// One incoming note's preview row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportNotePreview {
    pub id: String,
    pub title: String,
    pub status: ImportStatus,
}

/// A suggested mapping of an incoming category onto a local one (auto-suggesting near matches);
/// `suggested_local` is `None` when nothing matches and the import would create the category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryMapping {
    pub incoming: String,
    pub suggested_local: Option<String>,
}

/// The full preview the import view renders before the user commits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportPreview {
    pub manifest: PackManifest,
    pub notes: Vec<ImportNotePreview>,
    pub category_suggestions: Vec<CategoryMapping>,
}

/// Packs are plaintext-only (privacy-security.md "PIN-Locked Notes"): reject a pack that somehow
/// carries a note stamped with encryption metadata rather than silently importing an
/// undecryptable note. `PackNote::from_note` never sets this field, so its presence means the
/// pack came from an old buggy exporter or was hand-edited.
fn reject_ciphertext_looking_notes(pack: &Pack) -> CoreResult<()> {
    if pack.notes.iter().any(|n| n.encryption.is_some()) {
        return Err(CoreError::PinLock(
            "pack contains a note with encryption metadata; packs must be plaintext".to_string(),
        ));
    }
    Ok(())
}

/// Dry-run a pack against the current book: classify each note (new / update / locally-modified)
/// and suggest a local category for each incoming category.
pub fn preview_import(book: &Book, pack: &Pack) -> CoreResult<ImportPreview> {
    reject_ciphertext_looking_notes(pack)?;
    let notes = pack
        .notes
        .iter()
        .map(|pn| {
            Ok(ImportNotePreview {
                id: pn.id.clone(),
                title: pn.title.clone(),
                status: note_import_status(book, &pack.manifest.id, &pn.id)?,
            })
        })
        .collect::<CoreResult<Vec<_>>>()?;

    let local: Vec<String> = book
        .store
        .categories()?
        .into_iter()
        .map(|c| c.name)
        .collect();
    let incoming: BTreeSet<String> = pack
        .notes
        .iter()
        .flat_map(|n| n.categories.iter().cloned())
        .chain(pack.categories.iter().map(|c| c.name.clone()))
        .collect();
    let category_suggestions = incoming
        .into_iter()
        .map(|incoming| CategoryMapping {
            suggested_local: nearest_category(&incoming, &local),
            incoming,
        })
        .collect();

    Ok(ImportPreview {
        manifest: pack.manifest.clone(),
        notes,
        category_suggestions,
    })
}

/// How to handle a locally-modified note when re-importing a pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteResolution {
    /// Replace the local note's content with the pack's version and reset the baseline.
    Overwrite,
    /// 3-way CRDT merge (Loro): load the ancestor snapshot, apply the pack body as the remote
    /// edit, merge into the local live sidecar. Requires Loro feature.
    Merge,
    /// Leave the local note untouched; create a `Proposal` commentary child with the pack body.
    Commentary,
    /// Create a new note from the pack content; the original note becomes the user's fork.
    Duplicate,
    /// Do nothing — skip this note.
    Skip,
}

/// Choices made in the import UI: which notes to actually import, how to rename incoming
/// categories onto local ones, and per-note resolutions for locally-modified notes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImportOptions {
    pub selected_note_ids: Vec<String>,
    #[serde(default)]
    pub category_map: BTreeMap<String, String>,
    /// Resolution for each locally-modified note. Absent = Skip (default).
    #[serde(default)]
    pub resolutions: BTreeMap<String, NoteResolution>,
}

/// What an import actually did — per-action counts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReport {
    pub imported: Vec<String>,
    pub skipped_locally_modified: Vec<String>,
    pub created_categories: Vec<String>,
    pub overwritten: Vec<String>,
    pub merged: Vec<String>,
    pub commentary_created: Vec<String>,
    pub duplicated: Vec<String>,
}

/// Import the selected notes from `pack`, applying the category mapping and honoring the
/// per-note resolution for locally-modified notes. Auto-overwrites unmodified notes.
pub fn import_pack(book: &Book, pack: &Pack, options: &ImportOptions) -> CoreResult<ImportReport> {
    reject_ciphertext_looking_notes(pack)?;
    let selected: BTreeSet<&str> = options
        .selected_note_ids
        .iter()
        .map(String::as_str)
        .collect();
    let mut report = ImportReport::default();
    let mut needed_categories: BTreeSet<String> = BTreeSet::new();
    let mut bundled_commentary_parent_ids: BTreeSet<String> = BTreeSet::new();
    let mut updated_pack_baseline = false;

    // Load or create the manifest for this pack.
    let mut manifest = BookPackManifest::load(&book.root, &pack.manifest.id)?;
    manifest.pack_id = pack.manifest.id.clone();

    for pack_note in pack
        .notes
        .iter()
        .filter(|n| selected.contains(n.id.as_str()))
    {
        let id = NoteId::parse(&pack_note.id)?;
        let mapped = map_categories(&pack_note.categories, &options.category_map);
        needed_categories.extend(mapped.iter().cloned());

        let status = note_import_status(book, &pack.manifest.id, &pack_note.id)?;

        match status {
            ImportStatus::New => {
                // Create the note and record baseline.
                let mut note = new_pack_note(book, id.clone(), pack_note);
                note.title = pack_note.title.clone();
                note.summary = pack_note.summary.clone();
                note.body = pack_note.body.clone();
                note.categories = mapped;
                // Apply prior if it points at an already-imported or in-this-pack note.
                // The prior is already refined at export time; we restore it directly.
                note.prior = pack_note.prior.clone();
                record_membership(&mut note.metadata, &pack.manifest);
                note.metadata.dates.updated = chrono::Utc::now();
                book.save_note(&note)?;
                let baseline =
                    capture_baseline(book, &id, &pack_note.body, &pack.manifest.version)?;
                manifest.notes.insert(pack_note.id.clone(), baseline);
                updated_pack_baseline = true;
                report.imported.push(pack_note.id.clone());
                bundled_commentary_parent_ids.insert(pack_note.id.clone());
            }

            ImportStatus::Update => {
                // Unmodified re-import: overwrite content, refresh baseline.
                let mut note = book.store.read_note(&id)?;
                note.title = pack_note.title.clone();
                note.summary = pack_note.summary.clone();
                note.body = pack_note.body.clone();
                note.categories = mapped;
                record_membership(&mut note.metadata, &pack.manifest);
                note.metadata.dates.updated = chrono::Utc::now();
                book.save_note(&note)?;
                let baseline =
                    capture_baseline(book, &id, &pack_note.body, &pack.manifest.version)?;
                manifest.notes.insert(pack_note.id.clone(), baseline);
                updated_pack_baseline = true;
                report.imported.push(pack_note.id.clone());
                bundled_commentary_parent_ids.insert(pack_note.id.clone());
            }

            ImportStatus::LocallyModified => {
                let resolution = options
                    .resolutions
                    .get(&pack_note.id)
                    .copied()
                    .unwrap_or(NoteResolution::Skip);

                match resolution {
                    NoteResolution::Skip => {
                        report.skipped_locally_modified.push(pack_note.id.clone());
                    }

                    NoteResolution::Overwrite => {
                        let mut note = book.store.read_note(&id)?;
                        note.title = pack_note.title.clone();
                        note.summary = pack_note.summary.clone();
                        note.body = pack_note.body.clone();
                        note.categories = mapped;
                        record_membership(&mut note.metadata, &pack.manifest);
                        note.metadata.dates.updated = chrono::Utc::now();
                        book.save_note(&note)?;
                        let baseline =
                            capture_baseline(book, &id, &pack_note.body, &pack.manifest.version)?;
                        manifest.notes.insert(pack_note.id.clone(), baseline);
                        updated_pack_baseline = true;
                        report.overwritten.push(pack_note.id.clone());
                        bundled_commentary_parent_ids.insert(pack_note.id.clone());
                    }

                    NoteResolution::Merge => {
                        let merged_body =
                            try_crdt_merge(book, &id, &pack_note.id, &pack_note.body, &manifest)?;
                        let mut note = book.store.read_note(&id)?;
                        note.body = merged_body;
                        note.categories = mapped;
                        record_membership(&mut note.metadata, &pack.manifest);
                        note.metadata.dates.updated = chrono::Utc::now();
                        book.save_note(&note)?;
                        let baseline =
                            capture_baseline(book, &id, &pack_note.body, &pack.manifest.version)?;
                        manifest.notes.insert(pack_note.id.clone(), baseline);
                        updated_pack_baseline = true;
                        report.merged.push(pack_note.id.clone());
                        bundled_commentary_parent_ids.insert(pack_note.id.clone());
                    }

                    NoteResolution::Commentary => {
                        // Leave the local note untouched; surface the pack body as a Proposal.
                        crate::app::commentary::create_commentary(
                            book,
                            &pack_note.id,
                            CommentaryKind::Proposal,
                            &pack_note.body,
                        )?;
                        report.commentary_created.push(pack_note.id.clone());
                        // Baseline unchanged.
                    }

                    NoteResolution::Duplicate => {
                        // Create a new note carrying the pack content.
                        let new_id = NoteId::generate("note", &pack_note.title);
                        let mut dup = new_pack_note(book, new_id.clone(), pack_note);
                        dup.title = pack_note.title.clone();
                        dup.summary = pack_note.summary.clone();
                        dup.body = pack_note.body.clone();
                        dup.categories = mapped;
                        record_membership(&mut dup.metadata, &pack.manifest);
                        dup.metadata.dates.updated = chrono::Utc::now();
                        book.save_note(&dup)?;
                        let baseline = capture_baseline(
                            book,
                            &new_id,
                            &pack_note.body,
                            &pack.manifest.version,
                        )?;
                        manifest.notes.insert(new_id.to_string(), baseline);
                        updated_pack_baseline = true;

                        // Remove the original note from pack membership so it becomes a fork.
                        if let Ok(mut original) = book.store.read_note(&id) {
                            original
                                .metadata
                                .packs
                                .packs
                                .retain(|p| p != &pack.manifest.id);
                            original.metadata.packs.pack_version = None;
                            original.metadata.packs.locally_modified = false;
                            book.save_note(&original)?;
                        }
                        manifest.notes.remove(&pack_note.id);
                        report.duplicated.push(pack_note.id.clone());
                    }
                }
            }
        }
    }

    // Import bundled commentary (if any), creating children only for parents that this import
    // actually brought in or updated under their original pack id.
    for pack_commentary in &pack.commentary {
        let parent_id_str = pack_commentary.commentary.parent_note_id.to_string();
        if !bundled_commentary_parent_ids.contains(&parent_id_str) {
            continue;
        }
        // Only recreate if the parent was imported/present.
        let Ok(parent_id) = NoteId::parse(&parent_id_str) else {
            continue;
        };
        if book.store.read_note(&parent_id).is_err() {
            continue;
        }
        // Skip if we already have a commentary with this id.
        if let Ok(commentary_id) = NoteId::parse(&pack_commentary.id) {
            if book.read_commentary_note(&commentary_id).is_ok() {
                continue;
            }
        }
        // Build a new commentary note preserving the metadata.
        let meta = CommentaryMetadata::new(
            pack_commentary.commentary.parent_note_id.clone(),
            pack_commentary.commentary.kind,
            CommentarySource::User,
        );
        if let Ok(mut commentary_note) =
            book.new_commentary_note(pack_commentary.title.clone(), meta)
        {
            commentary_note.body = pack_commentary.body.clone();
            let _ = book.save_commentary_note(&commentary_note);
        }
    }

    if updated_pack_baseline {
        manifest.version = pack.manifest.version.clone();
        manifest.imported_at = chrono::Utc::now().to_rfc3339();
    }

    // Persist the updated manifest.
    manifest.save(&book.root)?;

    report.created_categories =
        ensure_categories(book, &needed_categories, pack, &options.category_map)?;
    Ok(report)
}

/// Create a brand-new book at `root` and import every note from `pack` into it.
///
/// If `Book::create` succeeds but `import_pack` fails the empty book folder remains on disk
/// (matches `create_book_in_parent` behavior — caller must clean up on error).
pub fn import_pack_as_new_book(root: &Path, name: &str, pack: &Pack) -> CoreResult<Book> {
    let book = Book::create(root, name)?;
    let all_ids: Vec<String> = pack.notes.iter().map(|n| n.id.clone()).collect();
    let options = ImportOptions {
        selected_note_ids: all_ids,
        category_map: Default::default(),
        resolutions: Default::default(),
    };
    import_pack(&book, pack, &options)?;
    Ok(book)
}

/// A fresh note shell carrying the pack note's identity; content is filled by the caller.
fn new_pack_note(book: &Book, id: NoteId, pack_note: &PackNote) -> Note {
    Note {
        id,
        object_type: pack_note.object_type,
        markdown_version: book.config.markdown.dialect_version.clone(),
        title: String::new(),
        summary: String::new(),
        body: String::new(),
        categories: Vec::new(),
        prior: None,
        location: None,
        asset: None,
        commentary: None,
        encryption: None,
        metadata: Metadata::now(),
        extra: Default::default(),
    }
}

/// Record (idempotently) that a note belongs to this pack at this version, clearing the
/// locally-modified flag since the note now matches the freshly imported pack content.
fn record_membership(metadata: &mut Metadata, manifest: &PackManifest) {
    if !metadata.packs.packs.contains(&manifest.id) {
        metadata.packs.packs.push(manifest.id.clone());
    }
    metadata.packs.pack_version = Some(manifest.version.clone());
    metadata.packs.locally_modified = false;
}

/// Classify how an incoming note id lands against the book's current state. Uses the
/// `BookPackManifest` baseline hash for accurate modification detection.
fn note_import_status(book: &Book, pack_id: &str, raw_id: &str) -> CoreResult<ImportStatus> {
    let Ok(id) = NoteId::parse(raw_id) else {
        return Ok(ImportStatus::New);
    };
    let Ok(existing) = book.store.read_note(&id) else {
        return Ok(ImportStatus::New);
    };
    // Use manifest baseline if available; fall back to the eager flag for back-compat.
    let manifest = BookPackManifest::load(&book.root, pack_id)?;
    if let Some(baseline) = manifest.notes.get(raw_id) {
        let current_hash = sha256_hex(&existing.body);
        if current_hash != baseline.base_body_sha256 {
            return Ok(ImportStatus::LocallyModified);
        }
        return Ok(ImportStatus::Update);
    }
    // No baseline yet (e.g. `_packs/` is device-local and never synced, so a second device has
    // no manifest for a pack imported elsewhere). The eager `locally_modified` flag is a
    // best-effort signal, not authoritative — nothing reliably sets it in every edit path, so
    // treat *any* existing member of this pack as possibly locally modified rather than trusting
    // an unset flag to mean "unchanged". The default resolution for `LocallyModified` is Skip, so
    // this fails safe: a real edit is never silently overwritten, at the cost of an extra prompt
    // when the note genuinely is unchanged.
    if existing.metadata.packs.packs.iter().any(|p| p == pack_id) {
        return Ok(ImportStatus::LocallyModified);
    }
    if existing.metadata.packs.packs.is_empty() {
        return Ok(ImportStatus::New);
    }
    Ok(ImportStatus::Update)
}

/// Capture a baseline for a note: seed a CRDT doc from `body`, write its snapshot as the note's
/// `_crdt/{ulid}.crdt` sidecar (so the live doc descends from the baseline for clean Loro merges
/// later), and return the `NoteBaseline` to store in the manifest.
fn capture_baseline(
    book: &Book,
    id: &NoteId,
    body: &str,
    pack_version: &str,
) -> CoreResult<NoteBaseline> {
    let backend = crate::crdt::select_crdt_backend(&book.config.sync);
    // Seed under a peer derived from the note and the baseline text, not the device actor: a
    // text-rebuilt seed under the device peer reuses (peer, counter) ids that this device's earlier
    // history for the note already holds elsewhere. Deterministic, so every device importing the
    // same pack body produces identical seed ops that merge without duplicating the text.
    let baseline_actor =
        crate::crdt::ActorId::new(format!("pack-baseline-{}-{}", id.ulid(), sha256_hex(body)));
    let doc = backend.new_document(&baseline_actor, body);
    let snapshot = doc.snapshot()?;
    let sidecar = layout::crdt_sidecar_path(&book.root, id);
    write_atomic(&sidecar, &snapshot)?;
    Ok(NoteBaseline {
        pack_version: pack_version.to_string(),
        base_body_sha256: sha256_hex(body),
        crdt_backend: backend.name().to_string(),
        base_crdt_snapshot_b64: base64::engine::general_purpose::STANDARD.encode(&snapshot),
    })
}

/// Perform a 3-way CRDT merge for a locally-modified note. Mirrors `try_crdt_merge_body` in
/// `commentary.rs`: load the ancestor from the stored baseline snapshot, set the pack body as the
/// remote edit, merge into the local live sidecar.
fn try_crdt_merge(
    book: &Book,
    id: &NoteId,
    raw_id: &str,
    pack_body: &str,
    manifest: &BookPackManifest,
) -> CoreResult<String> {
    // Retrieve the stored baseline for this note.
    let baseline = match manifest.notes.get(raw_id) {
        Some(b) if !b.base_crdt_snapshot_b64.is_empty() => b,
        _ => {
            // No Loro baseline — fall back to the pack body (treated as Overwrite).
            return Ok(pack_body.to_string());
        }
    };
    if baseline.crdt_backend != crate::crdt::LORO_BACKEND {
        return Ok(pack_body.to_string());
    }
    let backend = crate::crdt::select_crdt_backend(&book.config.sync);
    if backend.name() != crate::crdt::LORO_BACKEND {
        // Loro not compiled/active — fall back to pack body.
        return Ok(pack_body.to_string());
    }
    let actor = crate::sync::actor_id_for(&book.root)?;
    let pack_actor = crate::crdt::ActorId::new(format!("pack-import-{raw_id}"));
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(&baseline.base_crdt_snapshot_b64)
        .map_err(|e| crate::error::CoreError::InvalidBook(format!("decode pack baseline: {e}")))?;

    // Build a "proposal" doc from the ancestor, then set it to the pack body.
    let mut proposal_doc = backend.load_document(&pack_actor, &decoded)?;
    proposal_doc.set_text(pack_body);

    // Load the live local sidecar, fold in the current markdown body, then merge.
    let sidecar = layout::crdt_sidecar_path(&book.root, id);
    let current_note = book.store.read_note(id)?;
    let mut current_doc = if sidecar.exists() {
        // Corrupt sidecar: markdown is the source of truth, rebuild from it (the equality check
        // below then folds the current body in, which is a no-op since it's freshly seeded).
        backend
            .load_document(&actor, &std::fs::read(&sidecar)?)
            .unwrap_or_else(|_| backend.new_document(&actor, &current_note.body))
    } else {
        backend.new_document(&actor, &current_note.body)
    };
    if current_doc.text() != current_note.body {
        current_doc.set_text(&current_note.body);
    }
    current_doc.merge(&proposal_doc.snapshot()?)?;
    Ok(current_doc.text())
}

/// Rename each category through the map (`incoming → local`); unmapped names pass through.
fn map_categories(categories: &[String], map: &BTreeMap<String, String>) -> Vec<String> {
    categories
        .iter()
        .map(|c| map.get(c).cloned().unwrap_or_else(|| c.clone()))
        .collect()
}

/// Create any referenced category that does not exist locally, preferring the pack's definition
/// (icon/heading) and falling back to a bare category. Returns the names created.
fn ensure_categories(
    book: &Book,
    needed: &BTreeSet<String>,
    pack: &Pack,
    map: &BTreeMap<String, String>,
) -> CoreResult<Vec<String>> {
    let mut created = Vec::new();
    for name in needed {
        if book.store.read_category(name).is_ok() {
            continue;
        }
        // Find the pack's definition for this category (under its original, pre-mapping name).
        let definition = pack
            .categories
            .iter()
            .find(|c| map.get(&c.name).map(|m| m == name).unwrap_or(false) || &c.name == name);
        let mut category = definition.cloned().unwrap_or_else(|| Category::new(name));
        category.name = name.clone();
        book.store.write_category(&category)?;
        created.push(name.clone());
    }
    Ok(created)
}

/// Nearest local category for an incoming name: an exact case-insensitive match wins.
fn nearest_category(incoming: &str, local: &[String]) -> Option<String> {
    local
        .iter()
        .find(|name| name.eq_ignore_ascii_case(incoming))
        .cloned()
}

fn sha256_hex(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

#[cfg(test)]
mod tests;
