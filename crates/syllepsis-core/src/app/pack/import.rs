//! Import a pack into a book. Unchanged notes are refreshed; locally-modified ones follow the
//! user's resolution, but only a resolution that can really be honored is carried out (see
//! `classify::available_resolutions`) — anything else is skipped and reported, never replaced by
//! a different action.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use super::baseline::{capture_baseline, crdt_merge_body};
use super::classify::{
    available_resolutions, classify_incoming_note, IncomingNoteClassification, PackTrackedContent,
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

/// Import the selected notes from `pack`, applying the category mapping and honoring the
/// per-note resolution for locally-modified notes. Auto-overwrites unmodified notes.
pub fn import_pack(book: &Book, pack: &Pack, options: &ImportOptions) -> CoreResult<ImportReport> {
    reject_ciphertext_looking_notes(pack)?;
    reject_malformed_bundled_commentary_ids(pack)?;
    let selected: BTreeSet<&str> = options
        .selected_note_ids
        .iter()
        .map(String::as_str)
        .collect();
    let mut report = ImportReport::default();
    let mut needed_categories: BTreeSet<String> = BTreeSet::new();
    let mut bundled_commentary_parent_ids: BTreeSet<String> = BTreeSet::new();
    let mut updated_pack_baseline = false;

    let mut manifest = BookPackManifest::load(&book.root, &pack.manifest.id)?;
    manifest.pack_id = pack.manifest.id.clone();

    for pack_note in pack
        .notes
        .iter()
        .filter(|n| selected.contains(n.id.as_str()))
    {
        let id = NoteId::parse(&pack_note.id)?;
        let mapped = map_categories(&pack_note.categories, &options.category_map);
        let classification = classify_incoming_note(book, &manifest, &pack_note.id)?;

        let resolution = match classification.status {
            ImportStatus::New => {
                let mut note = new_pack_note(book, id.clone(), pack_note);
                // The prior is already refined at export time; restore it directly.
                note.prior = pack_note.prior.clone();
                apply_pack_content(&mut note, pack_note, mapped.clone(), &pack.manifest)?;
                book.save_note(&note)?;
                report.imported.push(pack_note.id.clone());
                None
            }
            ImportStatus::Update => {
                let mut note = existing_note(classification)?;
                apply_pack_content(&mut note, pack_note, mapped.clone(), &pack.manifest)?;
                book.save_note(&note)?;
                report.imported.push(pack_note.id.clone());
                None
            }
            ImportStatus::LocallyModified => {
                let requested = options
                    .resolutions
                    .get(&pack_note.id)
                    .copied()
                    .unwrap_or(NoteResolution::Skip);
                let available =
                    available_resolutions(book, &manifest, &pack_note.id, &classification);
                if available.contains(&requested) {
                    Some((requested, classification))
                } else {
                    let locked = classification
                        .existing
                        .as_ref()
                        .is_some_and(Note::is_pin_locked);
                    if locked {
                        report.skipped_pin_locked.push(pack_note.id.clone());
                    } else {
                        report.skipped_merge_unavailable.push(pack_note.id.clone());
                    }
                    continue;
                }
            }
        };

        let Some((resolution, classification)) = resolution else {
            // New / Update wrote the pack's content under the pack's id.
            needed_categories.extend(mapped.iter().cloned());
            record_baseline(book, &mut manifest, &id, pack_note, &mapped, &pack.manifest)?;
            updated_pack_baseline = true;
            bundled_commentary_parent_ids.insert(pack_note.id.clone());
            continue;
        };

        match resolution {
            NoteResolution::Skip => report.skipped_locally_modified.push(pack_note.id.clone()),
            NoteResolution::Overwrite => {
                let mut note = existing_note(classification)?;
                apply_pack_content(&mut note, pack_note, mapped.clone(), &pack.manifest)?;
                book.save_note(&note)?;
                needed_categories.extend(mapped.iter().cloned());
                record_baseline(book, &mut manifest, &id, pack_note, &mapped, &pack.manifest)?;
                updated_pack_baseline = true;
                report.overwritten.push(pack_note.id.clone());
                bundled_commentary_parent_ids.insert(pack_note.id.clone());
            }
            NoteResolution::Merge => {
                let merged_body =
                    crdt_merge_body(book, &id, &pack_note.id, &pack_note.body, &manifest)?;
                let mut note = existing_note(classification)?;
                refuse_pin_locked(&note)?;
                note.body = merged_body;
                // A merge keeps local category edits and adds the pack's.
                for category in &mapped {
                    if !note.categories.contains(category) {
                        note.categories.push(category.clone());
                    }
                }
                record_membership(&mut note.metadata, &pack.manifest);
                note.metadata.dates.updated = chrono::Utc::now();
                book.save_note(&note)?;
                needed_categories.extend(mapped.iter().cloned());
                record_baseline(book, &mut manifest, &id, pack_note, &mapped, &pack.manifest)?;
                updated_pack_baseline = true;
                report.merged.push(pack_note.id.clone());
                bundled_commentary_parent_ids.insert(pack_note.id.clone());
            }
            NoteResolution::Commentary => {
                // Leave the local note untouched; surface the pack body as a Proposal. The
                // baseline is unchanged.
                crate::app::commentary::create_commentary(
                    book,
                    &pack_note.id,
                    CommentaryKind::Proposal,
                    &pack_note.body,
                )?;
                report.commentary_created.push(pack_note.id.clone());
            }
            NoteResolution::Duplicate => {
                let new_id = NoteId::generate(pack_note.object_type.id_prefix(), &pack_note.title);
                let mut duplicate = new_pack_note(book, new_id.clone(), pack_note);
                apply_pack_content(&mut duplicate, pack_note, mapped.clone(), &pack.manifest)?;
                book.save_note(&duplicate)?;
                needed_categories.extend(mapped.iter().cloned());
                record_baseline(
                    book,
                    &mut manifest,
                    &new_id,
                    pack_note,
                    &mapped,
                    &pack.manifest,
                )?;
                updated_pack_baseline = true;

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
                manifest.notes.remove(&pack_note.id);
                report.duplicated.push(pack_note.id.clone());
            }
        }
    }

    if updated_pack_baseline {
        manifest.version = pack.manifest.version.clone();
        manifest.imported_at = chrono::Utc::now().to_rfc3339();
    }
    // Persist baselines before anything else can fail, so written notes are never left without
    // the record that protects later local edits.
    manifest.save(&book.root)?;

    import_bundled_commentary(book, pack, &bundled_commentary_parent_ids)?;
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

/// Writing plaintext into a sealed note would make it impossible to unlock; classification never
/// offers such a resolution, and this keeps that true for every write path.
fn refuse_pin_locked(note: &Note) -> CoreResult<()> {
    if note.is_pin_locked() {
        return Err(CoreError::PinLock(format!(
            "refusing to write pack content into PIN-locked note {}",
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
    refuse_pin_locked(note)?;
    note.title = pack_note.title.clone();
    note.summary = pack_note.summary.clone();
    note.body = pack_note.body.clone();
    note.categories = mapped_categories;
    record_membership(&mut note.metadata, pack_manifest);
    note.metadata.dates.updated = chrono::Utc::now();
    Ok(())
}

fn record_baseline(
    book: &Book,
    manifest: &mut BookPackManifest,
    id: &NoteId,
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
    let baseline = capture_baseline(book, id, &imported, &pack_manifest.version)?;
    manifest.notes.insert(id.to_string(), baseline);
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
