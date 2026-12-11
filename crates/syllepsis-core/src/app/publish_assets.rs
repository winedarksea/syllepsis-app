//! Publish assets: copy the inline `assets/...` files that published notes reference into
//! `<out>/assets/`, so `![image](assets/...)` resolves on the static site.
//!
//! Only rendered (published, non-withheld) notes are scanned, so an asset referenced solely by a
//! withheld or PIN-locked note is never copied. An asset a published note also references is
//! public through that note, so it is copied.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::app::image_assets::asset_references_in_body;
use crate::error::CoreResult;
use crate::model::{Note, ObjectType};
use crate::sort::{RenderItem, SplitRender};
use crate::sync::AssetRegistry;

/// Book folder holding tracked assets; references are `assets/...` relative to the book root.
const ASSETS_DIRECTORY: &str = "assets";

/// What the asset copy did, as `out_dir`-relative paths (which equal the book-relative paths).
#[derive(Debug, Default)]
pub(super) struct PublishedAssets {
    /// Copied into the publish folder; recorded in the manifest so stale cleanup can remove them.
    pub copied: Vec<String>,
    /// Referenced by a published note but missing or unreadable: absent, not a regular file,
    /// resolving outside the book's `assets/` folder, or failing to copy. Not copied.
    pub missing: Vec<String>,
}

/// Copy every asset referenced by `split`'s notes from `book_root` into `out_dir`. One asset
/// failing never aborts the publish: pages are already written and the manifest still has to be
/// saved, so the asset is reported in `missing` instead.
pub(super) fn copy_published_assets(
    book_root: &Path,
    out_dir: &Path,
    split: &SplitRender,
) -> CoreResult<PublishedAssets> {
    let mut result = PublishedAssets::default();
    // No assets folder (or an unreadable one) means every reference is missing.
    let canonical_assets_directory = book_root.join(ASSETS_DIRECTORY).canonicalize().ok();
    for relative_path in referenced_asset_paths(split) {
        let Some(source) = canonical_assets_directory
            .as_deref()
            .and_then(|assets_directory| {
                contained_regular_file(&book_root.join(&relative_path), assets_directory)
            })
        else {
            result.missing.push(relative_path);
            continue;
        };
        let destination = out_dir.join(&relative_path);
        // Publishing into the book folder itself (or onto a link to the book's file): the page
        // already resolves to the book's own file. Listing it in the manifest would let a later
        // publish's stale cleanup delete the user's image.
        if is_same_existing_file(&source, &destination) {
            continue;
        }
        match copy_by_rename(&source, &destination) {
            Ok(()) => result.copied.push(relative_path),
            Err(_) => result.missing.push(relative_path),
        }
    }
    Ok(result)
}

/// Put an `![title](assets/...)` line at the top of each Picture and Drawing note's body, so
/// publish and export show the object itself; the image lives only in `note.asset`. The notes are
/// in-memory copies already selected by the caller: privacy filtering is not done here. Run before
/// rendering, so the asset copy and the export inliner pick the reference up like any inline image.
/// PIN-locked notes render blank and are skipped. A path that would break inline Markdown link
/// syntax is skipped too; imported assets are always `assets/<ulid>.<ext>`.
pub(crate) fn show_object_assets_inline(book_root: &Path, notes: &mut [Note]) -> CoreResult<()> {
    let is_object_with_asset = |note: &Note| {
        matches!(note.object_type, ObjectType::Picture | ObjectType::Drawing)
            && note.asset.is_some()
            && !note.is_pin_locked()
    };
    if !notes.iter().any(is_object_with_asset) {
        return Ok(());
    }
    let registry = AssetRegistry::scan(book_root)?;
    for note in notes.iter_mut().filter(|note| is_object_with_asset(note)) {
        let Some(asset) = &note.asset else { continue };
        let Some(relative_path) = registry.resolve(&asset.uuid) else {
            continue;
        };
        if relative_path.contains(|c: char| c.is_whitespace() || "()<>".contains(c)) {
            continue;
        }
        let image_line = format!("![{}]({relative_path})", markdown_alt_text(&note.title));
        // The summary stands in for an empty body when rendered; keep it under the image.
        let shown_text = if note.body.trim().is_empty() {
            &note.summary
        } else {
            &note.body
        };
        note.body = if shown_text.trim().is_empty() {
            image_line
        } else {
            format!("{image_line}\n\n{shown_text}")
        };
    }
    Ok(())
}

/// `title` made safe as Markdown image alt text: brackets, backslashes and line breaks removed.
fn markdown_alt_text(title: &str) -> String {
    title
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !matches!(c, '[' | ']' | '\\'))
        .collect()
}

/// `image_source` as a self-contained `data:` URI when it is a book-relative `assets/...` path to a
/// supported image inside the book's `assets/` folder; `None` otherwise (the caller keeps the
/// reference as written). Used by the single-file HTML export, which has no folder beside it.
pub(crate) fn inline_asset_data_uri(book_root: &Path, image_source: &str) -> Option<String> {
    if !image_source.starts_with(&format!("{ASSETS_DIRECTORY}/")) {
        return None;
    }
    let lexically_contained = crate::sync::contained_join(book_root, image_source)?;
    let canonical_assets_directory = book_root.join(ASSETS_DIRECTORY).canonicalize().ok()?;
    let source = contained_regular_file(&lexically_contained, &canonical_assets_directory)?;
    let bytes = std::fs::read(&source).ok()?;
    let media_type = crate::app::image_assets::image_media_type_of_bytes(&bytes).ok()?;
    use base64::Engine as _;
    Some(format!(
        "data:{media_type};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// The canonical path of `path` if it is a regular file inside `canonical_assets_directory`. The
/// reference is lexically contained already, but a symlinked file or directory under `assets/`
/// could still lead outside the book, and that file must never reach the public site.
fn contained_regular_file(path: &Path, canonical_assets_directory: &Path) -> Option<PathBuf> {
    let canonical = path.canonicalize().ok()?;
    let is_regular_file = std::fs::metadata(&canonical).ok()?.is_file();
    (is_regular_file && canonical.starts_with(canonical_assets_directory)).then_some(canonical)
}

/// Copy to a temporary name beside `destination`, then rename over it. Renaming replaces a hard
/// link or symlink at `destination` instead of writing through it, so a link back into the book
/// can never truncate the book's own image.
fn copy_by_rename(source: &Path, destination: &Path) -> std::io::Result<()> {
    let parent = destination
        .parent()
        .ok_or_else(|| std::io::Error::other("asset destination has no parent folder"))?;
    std::fs::create_dir_all(parent)?;
    let file_name = destination
        .file_name()
        .ok_or_else(|| std::io::Error::other("asset destination has no file name"))?
        .to_string_lossy();
    let temporary = parent.join(format!(".{file_name}.publishing"));
    // A leftover temp (or a link planted at its name) is removed, not written through.
    match std::fs::remove_file(&temporary) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let copied =
        std::fs::copy(source, &temporary).and_then(|_| std::fs::rename(&temporary, destination));
    if copied.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    copied
}

/// True when both paths exist and are the same file: same canonical path, or (on unix) the same
/// device and inode, which also catches a hard link.
pub(super) fn is_same_existing_file(first: &Path, second: &Path) -> bool {
    if let (Ok(first), Ok(second)) = (first.canonicalize(), second.canonicalize()) {
        if first == second {
            return true;
        }
    }
    same_inode(first, second)
}

#[cfg(unix)]
fn same_inode(first: &Path, second: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(first), std::fs::metadata(second)) {
        (Ok(first), Ok(second)) => first.dev() == second.dev() && first.ino() == second.ino(),
        _ => false,
    }
}

/// Without inode identity a hard link goes undetected here; [`copy_by_rename`] still replaces it
/// rather than writing through it.
#[cfg(not(unix))]
fn same_inode(_first: &Path, _second: &Path) -> bool {
    false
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
