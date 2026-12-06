//! Turns a batch of changed paths into what changed in the book, with the app's own writes
//! filtered out (see `OwnWriteLedger`), so a save never comes back as an "external" change.

use std::collections::BTreeSet;
use std::path::Path;

use syllepsis_core::error::CoreResult;
use syllepsis_core::id::NoteId;
use syllepsis_core::storage::Book;

use super::classify::{classify_book_relative_path, watch_activity_kind, WatchedPathKind};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct ExternalChangeResolution {
    /// Some note file changed outside the app, even if its id could not be told (a deleted file
    /// whose name does not carry the id).
    pub(super) note_files_changed: bool,
    /// Notes whose file another program created, edited, renamed or deleted.
    pub(super) changed_note_ids: BTreeSet<String>,
    /// A sidecar changed, from this app's worker or a sync pull: derived caches are stale, but
    /// nothing needs embedding and no view needs reloading for it.
    pub(super) embedding_sidecar_changed: bool,
    /// An external category or config edit: every note's effective flags may have changed.
    pub(super) book_wide_change: bool,
    /// `(kind, relative path)` entries for the sync activity log.
    pub(super) activity: Vec<(&'static str, String)>,
}

impl ExternalChangeResolution {
    pub(super) fn is_empty(&self) -> bool {
        !self.note_files_changed && !self.embedding_sidecar_changed && !self.book_wide_change
    }
}

pub(super) fn resolve_external_changes(
    book: &Book,
    relative_paths: &BTreeSet<String>,
) -> CoreResult<ExternalChangeResolution> {
    let mut resolution = ExternalChangeResolution::default();
    let mut external_note_paths = Vec::new();
    for relative_path in relative_paths {
        match classify_book_relative_path(relative_path) {
            WatchedPathKind::Ignored | WatchedPathKind::Other => {}
            WatchedPathKind::EmbeddingSidecar => resolution.embedding_sidecar_changed = true,
            WatchedPathKind::BookWideFile => {
                if !is_own_write(book, relative_path) {
                    resolution.book_wide_change = true;
                    resolution
                        .activity
                        .push(("external_update", relative_path.clone()));
                }
            }
            WatchedPathKind::NoteFile => {
                if !is_own_write(book, relative_path) {
                    external_note_paths.push(relative_path.clone());
                    resolution
                        .activity
                        .push((watch_activity_kind(relative_path), relative_path.clone()));
                }
            }
        }
    }
    if external_note_paths.is_empty() {
        return Ok(resolution);
    }
    resolution.note_files_changed = true;
    // The index only knows files seen at the last scan or written by the app. A new, renamed or
    // deleted file needs one rescan (also so list views show it); an edit in place does not.
    let index_is_current = external_note_paths.iter().all(|relative_path| {
        book.store.note_id_at_relative_path(relative_path).is_some()
            && book.root.join(relative_path).exists()
    });
    if !index_is_current {
        book.store.refresh()?;
    }
    for relative_path in &external_note_paths {
        let note_id = book
            .store
            .note_id_at_relative_path(relative_path)
            .or_else(|| note_id_from_file_name(relative_path));
        if let Some(note_id) = note_id {
            resolution.changed_note_ids.insert(note_id.to_string());
        }
    }
    Ok(resolution)
}

fn is_own_write(book: &Book, relative_path: &str) -> bool {
    let current_bytes = std::fs::read(book.root.join(relative_path)).ok();
    book.store
        .is_own_write(relative_path, current_bytes.as_deref())
}

/// A deleted file is no longer indexed; its default `{id}.md` name still says which note it was.
fn note_id_from_file_name(relative_path: &str) -> Option<NoteId> {
    Path::new(relative_path)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .and_then(|stem| NoteId::parse(stem).ok())
}
