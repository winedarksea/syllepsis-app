//! Assemble a pack from a book. Privacy rules (privacy-security.md): hidden notes, notes in a
//! `hide_tagged_notes` category (or under such an ancestor, or in a category whose file is
//! unreadable), and pending-deletion notes never leave the device; PIN-locked notes and sealed commentary are skipped unless the user
//! explicitly chose to decrypt them with a session key. Packs never contain ciphertext.

use std::collections::BTreeSet;
use std::path::Path;

use super::{ExportPreview, ExportSpec, LockedNoteHandling};
use crate::error::{CoreError, CoreResult};
use crate::model::prior::PriorRef;
use crate::model::{Category, Note, ObjectType};
use crate::pack::{ExportKind, Pack, PackCommentary, PackManifest, PackNote};
use crate::pinlock::BookKey;
use crate::storage::{Book, NoteStore};

/// The notes a spec covers once the privacy rules have run, before locked notes are skipped or
/// decrypted. Both the exporter and its preview start here, so the preview cannot promise
/// anything the pack does not hold.
struct ExportSelection {
    /// Each note once, however many of the chosen categories it carries.
    notes: Vec<Note>,
    /// Notes the spec covers that stay home because they, or a category of theirs, are hidden.
    hidden_notes: usize,
    category_privacy: crate::search::CategoryPrivacyFlags,
}

fn select_notes_for_export(book: &Book, spec: &ExportSpec) -> CoreResult<ExportSelection> {
    // The same resolution views and search use, so an unreadable category file withholds its
    // notes here too instead of exporting them with unknown flags.
    let category_privacy = crate::app::search::category_privacy_flags(book)?;
    let wanted_categories: BTreeSet<&str> = spec.categories.iter().map(String::as_str).collect();
    let wanted_ids: BTreeSet<&str> = spec.note_ids.iter().map(String::as_str).collect();
    let is_covered = |note: &Note| {
        spec.export_all
            || wanted_ids.contains(note.id.as_str())
            || note
                .categories
                .iter()
                .any(|category| wanted_categories.contains(category.as_str()))
    };
    let (hidden, notes): (Vec<Note>, Vec<Note>) = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|note| note.object_type != ObjectType::Commentary)
        .filter(|note| note.metadata.lifecycle.marked_for_deletion_at.is_none())
        .filter(is_covered)
        .partition(|note| note.metadata.lifecycle.hidden || category_privacy.hides_note(note));
    Ok(ExportSelection {
        notes,
        hidden_notes: hidden.len(),
        category_privacy,
    })
}

/// The categories bundled with `notes`: every one they carry, except those that hide their notes.
fn categories_bundled_with(
    book: &Book,
    notes: &[Note],
    category_privacy: &crate::search::CategoryPrivacyFlags,
) -> CoreResult<Vec<Category>> {
    let used = category_names_of(notes);
    Ok(book
        .store
        .categories()?
        .into_iter()
        .filter(|c| used.contains(&c.name) && !category_privacy.hides_notes_tagged(&c.name))
        .collect())
}

fn category_names_of(notes: &[Note]) -> BTreeSet<String> {
    notes
        .iter()
        .flat_map(|note| note.categories.iter().cloned())
        .collect()
}

/// Count what [`build_pack_with_key`] would put in a pack for `spec`, without needing the session
/// key: with `Decrypt`, locked notes are counted as included.
pub fn preview_export(book: &Book, spec: &ExportSpec) -> CoreResult<ExportPreview> {
    let selection = select_notes_for_export(book, spec)?;
    let locked_notes = selection
        .notes
        .iter()
        .filter(|note| note.is_pin_locked())
        .count();
    let included: Vec<Note> = selection
        .notes
        .into_iter()
        .filter(|note| {
            spec.locked_note_handling == LockedNoteHandling::Decrypt || !note.is_pin_locked()
        })
        .collect();
    let included_ids = included.iter().map(|note| note.id.to_string()).collect();
    Ok(ExportPreview {
        notes: included.len(),
        categories: categories_bundled_with(book, &included, &selection.category_privacy)?.len(),
        locked_notes,
        hidden_notes: selection.hidden_notes,
        commentary: commentary_to_bundle(book, spec, &included_ids)?.len(),
    })
}

/// Assemble (but do not write) a pack from the book per `spec`. The categories the selected
/// notes use are bundled so the import side can recreate them. When `spec.export_all` is true
/// `export_kind` is `Book`; otherwise the category/id filter applies and it is `Pack`.
///
/// Use [`build_pack_with_key`] to control `spec.locked_note_handling` and learn how many locked
/// notes were skipped; this convenience wrapper always skips them (no session key available).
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
    let ExportSelection {
        notes: matched,
        category_privacy,
        ..
    } = select_notes_for_export(book, spec)?;

    // A locked note is either dropped or decrypted here, before anything downstream (category
    // usage, priors, the pack notes themselves) sees it.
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
                selected.push(crate::pinlock::decrypt_note(&note, require_key(key)?)?);
            }
        }
    }

    let selected_ids: BTreeSet<String> = selected.iter().map(|n| n.id.to_string()).collect();
    let used = category_names_of(&selected);
    let categories = categories_bundled_with(book, &selected, &category_privacy)?;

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
                keep.then(|| edge.clone())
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
    pack.commentary = bundled_commentary(book, spec, key, &selected_ids)?;
    Ok((pack, skipped_locked))
}

fn require_key(key: Option<&BookKey>) -> CoreResult<&BookKey> {
    key.ok_or_else(|| {
        CoreError::PinLock(
            "a session key is required to decrypt locked notes for export".to_string(),
        )
    })
}

/// Commentary children of exported parents, still sealed where they are sealed on disk. A parent
/// that was skipped (locked, hidden, deleted) is not in `exported_parent_ids`, so its commentary
/// stays home. Sealed commentary is kept only when the user chose Decrypt.
fn commentary_to_bundle(
    book: &Book,
    spec: &ExportSpec,
    exported_parent_ids: &BTreeSet<String>,
) -> CoreResult<Vec<Note>> {
    if !spec.include_commentary {
        return Ok(Vec::new());
    }
    Ok(book
        .read_all_commentary_notes()?
        .into_iter()
        .filter(|stored| {
            let Some(meta) = &stored.commentary else {
                return false;
            };
            let lifecycle = &stored.metadata.lifecycle;
            exported_parent_ids.contains(meta.parent_note_id.as_str())
                && lifecycle.marked_for_deletion_at.is_none()
                && !lifecycle.hidden
                && (spec.locked_note_handling == LockedNoteHandling::Decrypt
                    || !stored.is_pin_locked())
        })
        .collect())
}

/// [`commentary_to_bundle`] in the pack's shape, unsealed: never bundled as ciphertext.
fn bundled_commentary(
    book: &Book,
    spec: &ExportSpec,
    key: Option<&BookKey>,
    exported_parent_ids: &BTreeSet<String>,
) -> CoreResult<Vec<PackCommentary>> {
    let mut bundled = Vec::new();
    for stored in commentary_to_bundle(book, spec, exported_parent_ids)? {
        let commentary_note = if stored.is_pin_locked() {
            crate::pinlock::unseal_commentary_note(&stored, require_key(key)?)?
        } else {
            stored
        };
        let Some(meta) = commentary_note.commentary.clone() else {
            continue;
        };
        bundled.push(PackCommentary {
            id: commentary_note.id.to_string(),
            title: commentary_note.title,
            body: commentary_note.body,
            commentary: meta,
        });
    }
    Ok(bundled)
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
