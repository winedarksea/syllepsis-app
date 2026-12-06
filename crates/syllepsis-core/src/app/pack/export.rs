//! Assemble a pack from a book. Privacy rules (privacy-security.md): hidden notes, notes in a
//! `hide_tagged_notes` category (or under such an ancestor, or in a category whose file is
//! unreadable), and pending-deletion notes never leave the device; PIN-locked notes and sealed commentary are skipped unless the user
//! explicitly chose to decrypt them with a session key. Packs never contain ciphertext.

use std::collections::BTreeSet;
use std::path::Path;

use super::{ExportSpec, LockedNoteHandling};
use crate::error::{CoreError, CoreResult};
use crate::model::prior::PriorRef;
use crate::model::{Category, Note, ObjectType};
use crate::pack::{ExportKind, Pack, PackCommentary, PackManifest, PackNote};
use crate::pinlock::BookKey;
use crate::storage::{Book, NoteStore};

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
    // The same resolution views and search use, so an unreadable category file withholds its
    // notes here too instead of exporting them with unknown flags.
    let category_privacy = crate::app::search::category_privacy_flags(book)?;
    let book_categories = book.store.categories()?;
    let exportable_notes: Vec<Note> = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|note| note.object_type != ObjectType::Commentary)
        .filter(|note| note.metadata.lifecycle.marked_for_deletion_at.is_none())
        .filter(|note| !note.metadata.lifecycle.hidden && !category_privacy.hides_note(note))
        .collect();

    let matched: Vec<Note> = if spec.export_all {
        exportable_notes
    } else {
        let wanted_categories: BTreeSet<&str> =
            spec.categories.iter().map(String::as_str).collect();
        let wanted_ids: BTreeSet<&str> = spec.note_ids.iter().map(String::as_str).collect();
        exportable_notes
            .into_iter()
            .filter(|n| {
                wanted_ids.contains(n.id.as_str())
                    || n.categories
                        .iter()
                        .any(|c| wanted_categories.contains(c.as_str()))
            })
            .collect()
    };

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
    let used: BTreeSet<String> = selected
        .iter()
        .flat_map(|n| n.categories.iter().cloned())
        .collect();
    let categories: Vec<Category> = book_categories
        .into_iter()
        .filter(|c| used.contains(&c.name) && !category_privacy.hides_notes_tagged(&c.name))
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
    if spec.include_commentary {
        pack.commentary = bundled_commentary(book, spec, key, &selected_ids)?;
    }
    Ok((pack, skipped_locked))
}

fn require_key(key: Option<&BookKey>) -> CoreResult<&BookKey> {
    key.ok_or_else(|| {
        CoreError::PinLock(
            "a session key is required to decrypt locked notes for export".to_string(),
        )
    })
}

/// Commentary children of exported parents. A parent that was skipped (locked, hidden, deleted)
/// is not in `exported_parent_ids`, so its commentary stays home. Sealed commentary is unsealed
/// only when the user chose Decrypt; otherwise it is skipped, never bundled as ciphertext.
fn bundled_commentary(
    book: &Book,
    spec: &ExportSpec,
    key: Option<&BookKey>,
    exported_parent_ids: &BTreeSet<String>,
) -> CoreResult<Vec<PackCommentary>> {
    let mut bundled = Vec::new();
    for stored in book.read_all_commentary_notes()? {
        let Some(meta) = &stored.commentary else {
            continue;
        };
        let lifecycle = &stored.metadata.lifecycle;
        if !exported_parent_ids.contains(meta.parent_note_id.as_str())
            || lifecycle.marked_for_deletion_at.is_some()
            || lifecycle.hidden
        {
            continue;
        }
        let commentary_note = if stored.is_pin_locked() {
            match spec.locked_note_handling {
                LockedNoteHandling::Skip => continue,
                LockedNoteHandling::Decrypt => {
                    crate::pinlock::unseal_commentary_note(&stored, require_key(key)?)?
                }
            }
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
