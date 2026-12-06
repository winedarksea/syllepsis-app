//! The orphan-asset sweep: deletes tracked assets nothing references, and refuses to run when it
//! cannot see every reference.

use super::asset_references::{collect_every_asset_reference, AssetReferences};
use crate::error::CoreResult;
use crate::storage::Book;
use crate::sync::AssetRegistry;

/// Tracked assets touched this recently survive the orphan sweep even when unreferenced: a sync
/// peer may have delivered the image before the note that embeds it.
const ORPHAN_ASSET_SYNC_GRACE: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// What one orphan-asset sweep did. The sweep refuses to run whenever it cannot see every
/// reference, because a missed reference means deleting an image the user still uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrphanAssetSweep {
    /// Every reference was readable; these book-relative asset paths were deleted.
    Completed { deleted_asset_paths: Vec<String> },
    /// Nothing was deleted because some references could not be read.
    Skipped { reason: String },
}

/// Delete tracked assets that no note, commentary, or world references. This is the only path
/// that deletes inline images: forks and merges share asset files, so deleting a note must never
/// delete "its" images directly.
pub fn delete_orphaned_assets(book: &Book) -> CoreResult<OrphanAssetSweep> {
    delete_orphaned_assets_as_of(book, std::time::SystemTime::now())
}

pub(super) fn delete_orphaned_assets_as_of(
    book: &Book,
    now: std::time::SystemTime,
) -> CoreResult<OrphanAssetSweep> {
    let registry = AssetRegistry::scan(&book.root)?;
    if registry.is_empty() {
        return Ok(OrphanAssetSweep::Completed {
            deleted_asset_paths: Vec::new(),
        });
    }

    let mut references = AssetReferences::default();
    if let Err(reason) = collect_every_asset_reference(book, &mut references)? {
        tracing::warn!("orphan asset sweep skipped, nothing deleted: {reason}");
        return Ok(OrphanAssetSweep::Skipped { reason });
    }
    let AssetReferences {
        uuids: referenced_uuids,
        paths: referenced_paths,
    } = references;

    let mut deleted_asset_paths = Vec::new();
    for (uuid, relative_path) in registry.entries() {
        if referenced_uuids.contains(uuid) || referenced_paths.contains(relative_path) {
            continue;
        }
        let asset_path = book.root.join(relative_path);
        if let Ok(modified) = std::fs::metadata(&asset_path).and_then(|meta| meta.modified()) {
            if now.duration_since(modified).unwrap_or_default() < ORPHAN_ASSET_SYNC_GRACE {
                continue;
            }
        }
        let _ = std::fs::remove_file(&asset_path);
        let _ = std::fs::remove_file(book.root.join(format!("{relative_path}.uuid")));
        deleted_asset_paths.push(relative_path.to_string());
    }
    Ok(OrphanAssetSweep::Completed {
        deleted_asset_paths,
    })
}
