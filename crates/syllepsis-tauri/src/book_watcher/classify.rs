//! What a changed book-relative path means to the watcher.

use std::path::Path;

use syllepsis_core::storage::layout;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum WatchedPathKind {
    /// Device-local state, derived caches, CRDT sidecars, temp and editor scratch files. The app
    /// rewrites these constantly; reacting would loop.
    Ignored,
    /// A note markdown file anywhere the note scan looks.
    NoteFile,
    /// `_embeddings/{ulid}.svec`.
    EmbeddingSidecar,
    /// `_categories/*.md` or `_config.yaml`: changes what every note's flags and the config mean.
    BookWideFile,
    /// An image or SVG file that may be a Picture/Drawing note's image (its `.uuid` sidecar is not:
    /// re-pointing an id does not change the bytes an image vector describes).
    TrackedAsset,
    /// Anything else (commentary, worlds, book metadata): no watcher action.
    Other,
}

pub(super) fn classify_book_relative_path(relative_path: &str) -> WatchedPathKind {
    let components: Vec<&str> = relative_path.split('/').collect();
    if components.iter().copied().any(is_ignored_watch_file_name) {
        return WatchedPathKind::Ignored;
    }
    let first_component = components[0];
    if first_component == layout::SYNC_DIR
        || first_component == layout::DERIVED_DIR
        || first_component == layout::CRDT_DIR
    {
        return WatchedPathKind::Ignored;
    }
    let extension = Path::new(relative_path)
        .extension()
        .and_then(|extension| extension.to_str());
    if components.len() == 1 && first_component == layout::CONFIG_FILE {
        return WatchedPathKind::BookWideFile;
    }
    if first_component == layout::CATEGORIES_DIR {
        return if extension == Some("md") {
            WatchedPathKind::BookWideFile
        } else {
            WatchedPathKind::Other
        };
    }
    if first_component == layout::EMBEDDINGS_DIR {
        return if components.len() == 2 && extension == Some("svec") {
            WatchedPathKind::EmbeddingSidecar
        } else {
            WatchedPathKind::Other
        };
    }
    if syllepsis_core::sync::is_asset_path(relative_path) {
        return WatchedPathKind::TrackedAsset;
    }
    // Mirrors the note scan: no reserved folder at any depth, no reserved top-level file.
    let folders = &components[..components.len() - 1];
    if extension != Some("md")
        || folders.iter().any(|folder| layout::is_reserved_dir(folder))
        || (components.len() == 1 && layout::is_reserved_file(first_component))
    {
        return WatchedPathKind::Other;
    }
    WatchedPathKind::NoteFile
}

fn is_ignored_watch_file_name(name: &str) -> bool {
    name.is_empty()
        || name.starts_with('.')
        || name.ends_with('~')
        || name.ends_with(".tmp")
        || name.ends_with(".temp")
        // `write_atomic` temp files: `{filename}.tmp-{pid}-{seq}`.
        || name.contains(".tmp-")
        || name.ends_with(".swp")
        || name.ends_with(".swx")
        || name.contains(".sb-")
}

/// Activity-log kind for an external note-file change.
pub(super) fn watch_activity_kind(relative_path: &str) -> &'static str {
    if relative_path.contains(".conflict-") || relative_path.contains("Conflicted copy") {
        "conflict_detected"
    } else {
        "external_update"
    }
}
