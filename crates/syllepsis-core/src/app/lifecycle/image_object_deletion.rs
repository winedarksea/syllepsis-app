//! Immediate deletion of first-class Picture/Drawing notes. These skip the trash, so the guards
//! the delayed paths get from the trash window apply here up front: a lifecycle-locked object is
//! refused (its lock must be lowered first, which waits the confirmation delay), and the asset
//! file is only removed when nothing else (a fork, another note's inline image, a world backdrop)
//! still uses it.

use chrono::Utc;

use super::deletion_records::{category_privacy_for_deletion, settle_records_before_note_deletion};
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::{AssetMetadata, LockMode, Note, ObjectType};
use crate::storage::{Book, NoteStore};
use crate::sync::AssetRegistry;

/// Permanently delete a first-class Picture/Drawing note and, when no other object shares it, its
/// tracked asset.
pub fn delete_image_object_now(book: &Book, id: &str) -> CoreResult<()> {
    let id = NoteId::parse(id)?;
    let note = book.store.read_note(&id)?;
    if !matches!(note.object_type, ObjectType::Picture | ObjectType::Drawing) {
        return Err(CoreError::InvalidBook(
            "immediate asset deletion is only for picture and drawing notes".to_string(),
        ));
    }
    if note.metadata.lifecycle.lock != LockMode::None {
        return Err(CoreError::Locked(format!(
            "'{}' is locked; remove its lock before deleting it (removal waits the confirmation \
             delay)",
            note.title
        )));
    }
    let unshared_asset_path = match &note.asset {
        Some(asset) => unshared_asset_relative_path(book, &note, asset)?,
        None => None,
    };
    let category_privacy = category_privacy_for_deletion(book, std::slice::from_ref(&note))?;
    settle_records_before_note_deletion(book, &note, category_privacy.as_ref(), Utc::now())?;
    crate::app::commentary::delete_parent_commentary_now(book, note.id.as_str())?;
    book.delete_note(&id)?;
    if let Some(relative_path) = unshared_asset_path {
        let asset_path = book.root.join(&relative_path);
        // Best effort after the note is gone: a file left behind is an orphan the asset sweep
        // removes later, never a broken note.
        let _ = std::fs::remove_file(&asset_path);
        let _ = std::fs::remove_file(book.root.join(format!("{relative_path}.uuid")));
    }
    crate::app::search::purge_note_from_index(book, &id)
}

/// The asset's book-relative path when `owner` is its only user, or `None` when another object
/// references it, it is not tracked, or the other references cannot all be read (an unparseable
/// note, or a PIN-locked note without recorded refs): forks copy `asset` verbatim, so deleting
/// the file would break them, and an unknown reference must be assumed to exist.
fn unshared_asset_relative_path(
    book: &Book,
    owner: &Note,
    asset: &AssetMetadata,
) -> CoreResult<Option<String>> {
    let Some(relative_path) = AssetRegistry::scan(&book.root)?
        .resolve(&asset.uuid)
        .map(str::to_string)
    else {
        return Ok(None);
    };
    let notes = book.store.read_all_notes()?;
    let commentary_notes = book.read_all_commentary_notes()?;
    let worlds = book.store.worlds()?;
    // Checked after every read: each records its own part of `load_issues()`, and a skipped file
    // (e.g. a broken world still using this asset as backdrop) is an unknown reference.
    if !book.store.load_issues().is_empty() {
        return Ok(None);
    }
    for other in notes.iter().chain(commentary_notes.iter()) {
        if other.id.same_identity(&owner.id) {
            continue;
        }
        if other
            .asset
            .as_ref()
            .is_some_and(|other_asset| other_asset.uuid == asset.uuid)
        {
            return Ok(None);
        }
        match crate::app::image_assets::inline_asset_references_of(other) {
            Some(inline_paths) if !inline_paths.contains(&relative_path) => {}
            _ => return Ok(None),
        }
    }
    let used_as_backdrop = worlds
        .into_iter()
        .any(|world| world.backdrop.as_deref() == Some(asset.uuid.as_str()));
    Ok((!used_as_backdrop).then_some(relative_path))
}
