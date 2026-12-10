//! Dry-run of a pack against the current book: per-note status, the resolutions each note can
//! take, and category suggestions.

use std::collections::BTreeSet;

use super::classify::{available_resolutions, classify_incoming_note, has_lifecycle_lock};
use super::{CategoryMapping, ImportNotePreview, ImportPreview};
use crate::app::pack_manifest::BookPackManifest;
use crate::error::{CoreError, CoreResult};
use crate::pack::Pack;
use crate::storage::{Book, NoteStore};

/// Packs are plaintext-only (privacy-security.md "PIN-Locked Notes"): reject a pack that somehow
/// carries a note stamped with encryption metadata rather than silently importing an
/// undecryptable note. `PackNote::from_note` never sets this field, so its presence means the
/// pack came from an old buggy exporter or was hand-edited.
pub(super) fn reject_ciphertext_looking_notes(pack: &Pack) -> CoreResult<()> {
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
    let manifest = BookPackManifest::load(&book.root, &pack.manifest.id)?;
    let notes = pack
        .notes
        .iter()
        .map(|pn| {
            let classification = classify_incoming_note(book, &manifest, &pn.id)?;
            Ok(ImportNotePreview {
                id: pn.id.clone(),
                title: pn.title.clone(),
                status: classification.status,
                locked: classification
                    .existing
                    .as_ref()
                    .is_some_and(|note| note.is_pin_locked() || has_lifecycle_lock(note)),
                available_resolutions: available_resolutions(
                    book,
                    &manifest,
                    &pn.id,
                    &classification,
                ),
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

/// Nearest local category for an incoming name: an exact case-insensitive match wins.
fn nearest_category(incoming: &str, local: &[String]) -> Option<String> {
    local
        .iter()
        .find(|name| name.eq_ignore_ascii_case(incoming))
        .cloned()
}
