//! Publish assets: copy the inline `assets/...` files that published notes reference into
//! `<out>/assets/`, so `![image](assets/...)` resolves on the static site.
//!
//! Only rendered (published, non-withheld) notes are scanned, so an asset referenced solely by a
//! withheld or PIN-locked note is never copied. An asset a published note also references is
//! public through that note, so it is copied.

use std::collections::BTreeSet;
use std::path::Path;

use crate::app::image_assets::asset_references_in_body;
use crate::error::CoreResult;
use crate::sort::{RenderItem, SplitRender};

/// What the asset copy did, as `out_dir`-relative paths (which equal the book-relative paths).
#[derive(Debug, Default)]
pub(super) struct PublishedAssets {
    /// Copied into the publish folder; recorded in the manifest so stale cleanup can remove them.
    pub copied: Vec<String>,
    /// Referenced by a published note but not a regular file in the book (missing, a directory,
    /// or a symlink, which could point outside the book), so not copied.
    pub missing: Vec<String>,
}

/// Copy every asset referenced by `split`'s notes from `book_root` into `out_dir`.
pub(super) fn copy_published_assets(
    book_root: &Path,
    out_dir: &Path,
    split: &SplitRender,
) -> CoreResult<PublishedAssets> {
    let mut result = PublishedAssets::default();
    for relative_path in referenced_asset_paths(split) {
        let source = book_root.join(&relative_path);
        let is_regular_file = std::fs::symlink_metadata(&source)
            .map(|metadata| metadata.file_type().is_file())
            .unwrap_or(false);
        if !is_regular_file {
            result.missing.push(relative_path);
            continue;
        }
        let destination = out_dir.join(&relative_path);
        // Publishing into the book folder itself: the page already resolves to the book's own
        // file. Copying would truncate it (source == destination), and listing it in the
        // manifest would let a later publish's stale cleanup delete the user's image.
        if is_same_existing_file(&source, &destination) {
            continue;
        }
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&source, &destination)?;
        result.copied.push(relative_path);
    }
    Ok(result)
}

/// True when both paths exist and resolve to the same file.
pub(super) fn is_same_existing_file(first: &Path, second: &Path) -> bool {
    match (first.canonicalize(), second.canonicalize()) {
        (Ok(first), Ok(second)) => first == second,
        _ => false,
    }
}

/// Book-relative asset paths in every rendered note. `asset_references_in_body` already drops
/// paths that could escape `assets/`. PIN-locked notes render blank, so they contribute nothing.
fn referenced_asset_paths(split: &SplitRender) -> BTreeSet<String> {
    split
        .chapters
        .iter()
        .flat_map(|chapter| chapter.items.iter())
        .chain(split.loose.iter())
        .filter_map(|item| match item {
            RenderItem::Note(note) if !note.pin_locked => Some(note),
            _ => None,
        })
        .flat_map(|note| {
            // The summary is rendered in place of an empty body, so scan both.
            let mut paths = asset_references_in_body(&note.body);
            paths.extend(asset_references_in_body(&note.summary));
            paths
        })
        .collect()
}
