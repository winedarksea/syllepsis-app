//! Import a pack into a book. Unchanged notes are refreshed; locally-modified ones follow the
//! user's resolution, but only a resolution that can really be honored is carried out (see
//! `classify::available_resolutions`) — anything else is skipped and reported, never replaced by
//! a different action. The one rerouting is the lock's own rule: on a lifecycle-locked note a
//! requested Overwrite/Merge becomes a Commentary proposal, exactly as `update_note` turns a body
//! edit of such a note into a proposal, so both texts are kept.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use super::baseline::{crdt_merge_body, prepare_baseline};
use super::classify::{
    available_resolutions, classify_incoming_note, has_lifecycle_lock, IncomingNoteClassification,
    PackTrackedContent,
};
use super::preview::reject_ciphertext_looking_notes;
use super::{ImportOptions, ImportReport, ImportStatus, NoteResolution};
use crate::app::pack_manifest::BookPackManifest;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::metadata::Metadata;
use crate::model::{
    Category, CommentaryKind, CommentaryMetadata, CommentarySource, Note, ObjectType,
};
use crate::pack::{Pack, PackManifest, PackNote};
use crate::storage::{layout, Book, NoteStore};

/// One selected pack note, parsed and classified before anything is written.
struct PlannedNoteImport<'a> {
    pack_note: &'a PackNote,
    id: NoteId,
    mapped_categories: Vec<String>,
    classification: IncomingNoteClassification,
}

/// What the write pass accumulates; kept apart from the manifest so the manifest can be saved
/// even when a write fails part-way.
#[derive(Default)]
struct ImportProgress {
    report: ImportReport,
    needed_categories: BTreeSet<String>,
    bundled_commentary_parent_ids: BTreeSet<String>,
    updated_pack_baseline: bool,
}

/// Import the selected notes from `pack`, applying the category mapping and honoring the
/// per-note resolution for locally-modified notes. Auto-overwrites unmodified notes.
pub fn import_pack(book: &Book, pack: &Pack, options: &ImportOptions) -> CoreResult<ImportReport> {
    reject_ciphertext_looking_notes(pack)?;
    reject_malformed_bundled_commentary_ids(pack)?;
    let mut manifest = BookPackManifest::load(&book.root, &pack.manifest.id)?;
    manifest.pack_id = pack.manifest.id.clone();

    // Every selected note is parsed and classified first: an unreadable local note or a hostile
    // id anywhere in the pack fails the import before any note is written.
    let planned = plan_selected_note_imports(book, pack, options, &manifest)?;

    let mut progress = ImportProgress::default();
    let write_result = planned.into_iter().try_for_each(|plan| {
        import_planned_note(book, pack, options, &mut manifest, &mut progress, plan)
    });
    if write_result.is_ok() && progress.updated_pack_baseline {
        manifest.version = pack.manifest.version.clone();
        manifest.imported_at = chrono::Utc::now().to_rfc3339();
    }
    // Saved even when a write failed part-way, so every note already written keeps the baseline
    // that protects later local edits.
    let manifest_saved = manifest.save(&book.root);
    write_result?;
    manifest_saved?;

    import_bundled_commentary(book, pack, &progress.bundled_commentary_parent_ids)?;
    let mut report = progress.report;
    report.created_categories = ensure_categories(
        book,
        &progress.needed_categories,
        pack,
        &options.category_map,
    )?;
    Ok(report)
}

fn plan_selected_note_imports<'a>(
    book: &Book,
    pack: &'a Pack,
    options: &ImportOptions,
    manifest: &BookPackManifest,
) -> CoreResult<Vec<PlannedNoteImport<'a>>> {
    let selected: BTreeSet<&str> = options
        .selected_note_ids
        .iter()
        .map(String::as_str)
        .collect();
    let mut seen_ids: HashSet<&str> = HashSet::new();
    let mut planned = Vec::new();
    for pack_note in pack
        .notes
        .iter()
        .filter(|n| selected.contains(n.id.as_str()))
    {
        // A second copy would be classified against the state before the first was written.
        if !seen_ids.insert(pack_note.id.as_str()) {
            return Err(CoreError::InvalidBook(format!(
                "pack lists note {} more than once",
                pack_note.id
            )));
        }
        planned.push(PlannedNoteImport {
            id: NoteId::parse(&pack_note.id)?,
            mapped_categories: map_categories(&pack_note.categories, &options.category_map),
            classification: classify_incoming_note(book, manifest, &pack_note.id)?,
            pack_note,
        });
    }
    Ok(planned)
}

fn import_planned_note(
    book: &Book,
    pack: &Pack,
    options: &ImportOptions,
    manifest: &mut BookPackManifest,
    progress: &mut ImportProgress,
    plan: PlannedNoteImport<'_>,
) -> CoreResult<()> {
    let PlannedNoteImport {
        pack_note,
        id,
        mapped_categories: mapped,
        classification,
    } = plan;
    let raw_id = pack_note.id.clone();

    let resolution = match classification.status {
        ImportStatus::New | ImportStatus::Update => {
            let mut note = match classification.status {
                ImportStatus::New => {
                    let mut note = new_pack_note(book, id.clone(), pack_note);
                    // The prior is already refined at export time; restore it directly.
                    note.prior = pack_note.prior.clone();
                    note
                }
                _ => existing_note(classification)?,
            };
            apply_pack_content(&mut note, pack_note, mapped.clone(), &pack.manifest)?;
            save_with_baseline(book, manifest, &note, pack_note, &mapped, &pack.manifest)?;
            progress.report.imported.push(raw_id.clone());
            progress.needed_categories.extend(mapped);
            progress.updated_pack_baseline = true;
            progress.bundled_commentary_parent_ids.insert(raw_id);
            return Ok(());
        }
        ImportStatus::LocallyModified => {
            let requested = options
                .resolutions
                .get(&raw_id)
                .copied()
                .unwrap_or(NoteResolution::Skip);
            let lifecycle_locked = classification
                .existing
                .as_ref()
                .is_some_and(has_lifecycle_lock);
            let resolution = match requested {
                NoteResolution::Overwrite | NoteResolution::Merge if lifecycle_locked => {
                    NoteResolution::Commentary
                }
                other => other,
            };
            let available = available_resolutions(book, manifest, &raw_id, &classification);
            if !available.contains(&resolution) {
                let pin_locked = classification
                    .existing
                    .as_ref()
                    .is_some_and(Note::is_pin_locked);
                if pin_locked {
                    progress.report.skipped_pin_locked.push(raw_id);
                } else {
                    progress.report.skipped_merge_unavailable.push(raw_id);
                }
                return Ok(());
            }
            resolution
        }
    };

    match resolution {
        NoteResolution::Skip => progress.report.skipped_locally_modified.push(raw_id),
        NoteResolution::Overwrite => {
            let mut note = existing_note(classification)?;
            apply_pack_content(&mut note, pack_note, mapped.clone(), &pack.manifest)?;
            save_with_baseline(book, manifest, &note, pack_note, &mapped, &pack.manifest)?;
            progress.needed_categories.extend(mapped);
            progress.updated_pack_baseline = true;
            progress.report.overwritten.push(raw_id.clone());
            progress.bundled_commentary_parent_ids.insert(raw_id);
        }
        NoteResolution::Merge => {
            let mut note = existing_note(classification)?;
            refuse_locked_body_rewrite(&note)?;
            note.body = crdt_merge_body(book, &id, &raw_id, &pack_note.body, manifest)?;
            // A merge keeps local category edits and adds the pack's.
            for category in &mapped {
                if !note.categories.contains(category) {
                    note.categories.push(category.clone());
                }
            }
            record_membership(&mut note.metadata, &pack.manifest);
            note.metadata.dates.updated = chrono::Utc::now();
            save_with_baseline(book, manifest, &note, pack_note, &mapped, &pack.manifest)?;
            progress.needed_categories.extend(mapped);
            progress.updated_pack_baseline = true;
            progress.report.merged.push(raw_id.clone());
            progress.bundled_commentary_parent_ids.insert(raw_id);
        }
        NoteResolution::Commentary => {
            // Leave the local note untouched; surface the pack body as a Proposal. The
            // baseline is unchanged, so the pack change stays pending.
            crate::app::commentary::create_commentary(
                book,
                &raw_id,
                CommentaryKind::Proposal,
                &pack_note.body,
            )?;
            progress.report.commentary_created.push(raw_id);
        }
        NoteResolution::Duplicate => {
            let new_id = NoteId::generate(pack_note.object_type.id_prefix(), &pack_note.title);
            let mut duplicate = new_pack_note(book, new_id, pack_note);
            apply_pack_content(&mut duplicate, pack_note, mapped.clone(), &pack.manifest)?;
            save_with_baseline(
                book,
                manifest,
                &duplicate,
                pack_note,
                &mapped,
                &pack.manifest,
            )?;
            progress.needed_categories.extend(mapped);
            progress.updated_pack_baseline = true;

            // The original leaves the pack and becomes the user's fork. Only membership
            // metadata changes, so a locked original stays sealed.
            let mut original = existing_note(classification)?;
            if original.metadata.packs.packs.contains(&pack.manifest.id) {
                original
                    .metadata
                    .packs
                    .packs
                    .retain(|p| p != &pack.manifest.id);
                original.metadata.packs.pack_version = None;
                original.metadata.packs.locally_modified = false;
                book.save_note(&original)?;
            }
            manifest.notes.remove(&raw_id);
            progress.report.duplicated.push(raw_id);
        }
    }
    Ok(())
}

/// Create a brand-new book at `root` and import every note from `pack` into it.
///
/// If `Book::create` succeeds but `import_pack` fails the empty book folder remains on disk
/// (matches `create_book_in_parent` behavior — caller must clean up on error).
pub fn import_pack_as_new_book(root: &Path, name: &str, pack: &Pack) -> CoreResult<Book> {
    let book = Book::create(root, name)?;
    let options = ImportOptions {
        selected_note_ids: pack.notes.iter().map(|n| n.id.clone()).collect(),
        category_map: Default::default(),
        resolutions: Default::default(),
    };
    import_pack(&book, pack, &options)?;
    Ok(book)
}

fn existing_note(classification: IncomingNoteClassification) -> CoreResult<Note> {
    classification.existing.ok_or_else(|| {
        CoreError::NotFound("pack import expected an existing note for this id".to_string())
    })
}

/// Classification never offers a body rewrite of a locked note; this keeps that true for every
/// write path. PIN: plaintext in a sealed note could never be unlocked again. Lifecycle lock: the
/// rewrite would skip the unlock delay or fact-check gate.
fn refuse_locked_body_rewrite(note: &Note) -> CoreResult<()> {
    if note.is_pin_locked() {
        return Err(CoreError::PinLock(format!(
            "refusing to write pack content into PIN-locked note {}",
            note.id
        )));
    }
    if has_lifecycle_lock(note) {
        return Err(CoreError::Locked(format!(
            "refusing to rewrite lifecycle-locked note {} from a pack; use a proposal",
            note.id
        )));
    }
    Ok(())
}

/// Replace the tracked fields with the pack's version and record membership.
fn apply_pack_content(
    note: &mut Note,
    pack_note: &PackNote,
    mapped_categories: Vec<String>,
    pack_manifest: &PackManifest,
) -> CoreResult<()> {
    refuse_locked_body_rewrite(note)?;
    note.title = pack_note.title.clone();
    note.summary = pack_note.summary.clone();
    note.body = pack_note.body.clone();
    note.categories = mapped_categories;
    record_membership(&mut note.metadata, pack_manifest);
    note.metadata.dates.updated = chrono::Utc::now();
    Ok(())
}

/// Save `note` and record its baseline. The baseline (and the extended live sidecar) is prepared
/// before the save so an unreadable sidecar stops the import first; the manifest entry is added
/// only once the sidecar matches it, so a failure leaves the note unbaselined (next import: Skip)
/// rather than baselined against a sidecar that does not descend from it.
fn save_with_baseline(
    book: &Book,
    manifest: &mut BookPackManifest,
    note: &Note,
    pack_note: &PackNote,
    mapped_categories: &[String],
    pack_manifest: &PackManifest,
) -> CoreResult<()> {
    let imported = PackTrackedContent {
        title: &pack_note.title,
        summary: &pack_note.summary,
        categories: mapped_categories,
        body: &pack_note.body,
    };
    let prepared = prepare_baseline(
        book,
        &note.id,
        &imported,
        &note.body,
        &pack_manifest.version,
    )?;
    book.save_note(note)?;
    prepared.write_live_sidecar()?;
    manifest
        .notes
        .insert(note.id.to_string(), prepared.baseline);
    Ok(())
}

/// Bundled commentary keeps its pack id so a re-import can recognize it; a malformed or
/// non-commentary id would make that impossible, so the pack is refused before anything is
/// written.
fn reject_malformed_bundled_commentary_ids(pack: &Pack) -> CoreResult<()> {
    for pack_commentary in &pack.commentary {
        let id = NoteId::parse(&pack_commentary.id)?;
        if id.type_prefix() != ObjectType::Commentary.id_prefix() {
            return Err(CoreError::InvalidId(format!(
                "bundled commentary id {} is not a commentary id",
                pack_commentary.id
            )));
        }
    }
    Ok(())
}

/// Recreate bundled commentary for parents this import brought in or refreshed under their pack
/// id. Commentary already present (same ULID, or any file at its path — even one that fails to
/// parse) is left alone, so re-importing never duplicates or overwrites it.
fn import_bundled_commentary(
    book: &Book,
    pack: &Pack,
    imported_parent_ids: &BTreeSet<String>,
) -> CoreResult<()> {
    if pack.commentary.is_empty() {
        return Ok(());
    }
    let existing_commentary_ulids: HashSet<String> = book
        .read_all_commentary_notes()?
        .into_iter()
        .map(|note| note.id.ulid().to_string())
        .collect();
    let commentary_dir = layout::commentary_dir(&book.root);
    for pack_commentary in &pack.commentary {
        let parent_id = &pack_commentary.commentary.parent_note_id;
        if !imported_parent_ids.contains(parent_id.as_str()) {
            continue;
        }
        let commentary_id = NoteId::parse(&pack_commentary.id)?;
        if existing_commentary_ulids.contains(commentary_id.ulid())
            || commentary_dir
                .join(layout::note_filename(&commentary_id))
                .exists()
        {
            continue;
        }
        // Fresh metadata: merge bases and job fields describe the source book, not this one.
        let mut commentary_note = Note::new(
            ObjectType::Commentary,
            pack_commentary.title.clone(),
            book.config.markdown.dialect_version.clone(),
        );
        commentary_note.id = commentary_id;
        commentary_note.commentary = Some(CommentaryMetadata::new(
            parent_id.clone(),
            pack_commentary.commentary.kind,
            CommentarySource::User,
        ));
        commentary_note.body = pack_commentary.body.clone();
        book.save_commentary_note(&commentary_note)?;
    }
    Ok(())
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
