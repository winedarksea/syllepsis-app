//! Turns a batch of changed paths into what changed in the book, with the app's own writes
//! filtered out (see `OwnWriteLedger`), so a save never comes back as an "external" change.

use std::collections::BTreeSet;
use std::path::Path;

use syllepsis_core::app::search_cache::CacheScope;
use syllepsis_core::error::CoreResult;
use syllepsis_core::id::NoteId;
use syllepsis_core::storage::{layout, Book};

use super::classify::{classify_book_relative_path, watch_activity_kind, WatchedPathKind};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct ExternalChangeResolution {
    /// Some note file changed outside the app, even if its id could not be told (a deleted file
    /// whose name does not carry the id).
    pub(super) note_files_changed: bool,
    /// Notes whose file another program created, edited, renamed or deleted.
    pub(super) changed_note_ids: BTreeSet<String>,
    /// A changed note file whose note could not be told (neither indexed nor named by its id).
    pub(super) unidentified_note_file_changed: bool,
    /// A sidecar changed, from this app's worker or a sync pull: derived caches are stale, but
    /// nothing needs embedding and no view needs reloading for it.
    pub(super) embedding_sidecar_changed: bool,
    /// File stems of the changed sidecars (`_embeddings/{ulid}.svec`): the notes they belong to.
    pub(super) changed_sidecar_note_ulids: BTreeSet<String>,
    /// Ulids of notes whose file now holds the app's own last write. No reload, embed or notice
    /// for these, but derived caches still drop them: restoring the app's bytes (a git checkout,
    /// a sync revert) after an external version was cached must not leave that version served.
    pub(super) own_write_note_ulids: BTreeSet<String>,
    /// Image/SVG files that changed. Mapping them to their Picture/Drawing notes walks the assets
    /// and reads every note, so it runs after the book mutex is released (see `apply`).
    pub(super) changed_asset_paths: BTreeSet<String>,
    /// An external category or config edit: every note's effective flags may have changed.
    pub(super) book_wide_change: bool,
    /// `_config.yaml` was in the batch (own write or not) or the OS dropped events: the open book
    /// must compare it with its revision, or the next settings save would be judged against a
    /// config it never saw.
    pub(super) config_file_may_have_changed: bool,
    /// `(kind, relative path)` entries for the sync activity log.
    pub(super) activity: Vec<(&'static str, String)>,
}

impl ExternalChangeResolution {
    pub(super) fn is_empty(&self) -> bool {
        !self.note_files_changed
            && !self.embedding_sidecar_changed
            && !self.book_wide_change
            && self.own_write_note_ulids.is_empty()
            && self.changed_asset_paths.is_empty()
    }

    /// What derived caches must drop: the changed notes and sidecars, or everything after a
    /// category/config edit or a note file whose note is unknown.
    pub(super) fn derived_cache_scope(&self) -> CacheScope {
        if self.book_wide_change || self.unidentified_note_file_changed {
            return CacheScope::All;
        }
        match CacheScope::for_note_ids(self.changed_note_ids.iter().map(String::as_str)) {
            CacheScope::Notes(mut note_ulids) => {
                note_ulids.extend(self.changed_sidecar_note_ulids.iter().cloned());
                note_ulids.extend(self.own_write_note_ulids.iter().cloned());
                CacheScope::Notes(note_ulids)
            }
            CacheScope::All => CacheScope::All,
        }
    }
}

/// The OS dropped events or reported a whole folder: rescan the index and treat the change as
/// book-wide, since any note, category or config file may have changed.
pub(super) fn resolve_full_rescan(book: &Book) -> CoreResult<ExternalChangeResolution> {
    book.store.refresh()?;
    Ok(ExternalChangeResolution {
        note_files_changed: true,
        book_wide_change: true,
        config_file_may_have_changed: true,
        ..ExternalChangeResolution::default()
    })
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
            // The app's own asset writes are not filtered: the command that wrote one queued its
            // note already, and the staleness check makes a second queue a no-op.
            WatchedPathKind::TrackedAsset => {
                resolution.changed_asset_paths.insert(relative_path.clone());
            }
            WatchedPathKind::EmbeddingSidecar => {
                resolution.embedding_sidecar_changed = true;
                if let Some(stem) = Path::new(relative_path)
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                {
                    resolution
                        .changed_sidecar_note_ulids
                        .insert(stem.to_string());
                }
            }
            WatchedPathKind::BookWideFile => {
                // The config is reconciled by revision, not ownership: the ledger knows only the
                // app's last write, so a revert to those bytes after an adopted external edit
                // looks "own" yet differs from the live config.
                resolution.config_file_may_have_changed |= relative_path == layout::CONFIG_FILE;
                if !is_own_write(book, relative_path) {
                    resolution.book_wide_change = true;
                    resolution
                        .activity
                        .push(("external_update", relative_path.clone()));
                }
            }
            WatchedPathKind::NoteFile => {
                if is_own_write(book, relative_path) {
                    if let Some(note_id) = book
                        .store
                        .note_id_at_relative_path(relative_path)
                        .or_else(|| note_id_from_file_name(relative_path))
                    {
                        resolution
                            .own_write_note_ulids
                            .insert(note_id.ulid().to_string());
                    }
                } else {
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
        match note_id {
            Some(note_id) => {
                resolution.changed_note_ids.insert(note_id.to_string());
            }
            None => resolution.unidentified_note_file_changed = true,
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
