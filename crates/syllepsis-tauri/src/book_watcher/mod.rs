//! Watches the open book's folder for changes made by other programs (an external editor, a
//! sync client, another device's sidecars) and keeps the app consistent with them (decision 9):
//!
//! - a note file: derived caches are invalidated, the note is queued for embedding when it may
//!   be embedded and its sidecar is stale, and open views are told to refresh;
//! - an `_embeddings/*.svec` file: derived caches are invalidated;
//! - `_categories/` or `_config.yaml`: everything is invalidated, the local-AI worker reopens its
//!   cached book, stale notes are re-queued, and open views refresh;
//! - `_derived/`, `_sync/`, `_crdt/` and temp files are ignored.
//!
//! The app's own writes are recognised by content (`FsNoteStore::is_own_write`) and skipped, so a
//! save neither reloads the editor that made it nor queues a second embed; the worker's own
//! sidecar writes only invalidate caches, so nothing loops.
//!
//! Started from every command that opens or creates a book, replacing the previous book's
//! watcher. Events are batched (`BookWatcherTimings`) on a thread of their own, so the notify
//! callback never takes the book lock.

mod classify;
mod resolve;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use notify::{RecursiveMode, Watcher};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use syllepsis_core::embeddings::note_embedding_is_stale;
use syllepsis_core::id::NoteId;
use syllepsis_core::sync::{append_activity, SyncActivityEvent};

use crate::book_lock::lock_book;
use crate::state::AppState;
use resolve::resolve_external_changes;

/// Tells open views which notes changed outside the app. Mirrored in
/// `frontend/src/lib/useNotesChangedExternally.ts`.
pub const NOTES_CHANGED_EXTERNALLY_EVENT: &str = "notes-changed-externally";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NotesChangedExternallyPayload {
    pub book_root: String,
    pub note_ids: Vec<String>,
    /// Categories or config changed: every view should refresh, not only those showing
    /// `note_ids`.
    pub book_wide: bool,
}

/// Batching for watcher events. A save from another program, or a sync pull, arrives as a burst
/// of create/modify/rename events; acting once per burst keeps rescans and view refreshes rare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookWatcherTimings {
    /// A batch closes after this long without a new event.
    pub quiet_period: Duration,
    /// ...or after this long in total, so a continuous stream of writes still gets handled.
    pub maximum_batch_delay: Duration,
}

impl Default for BookWatcherTimings {
    fn default() -> Self {
        BookWatcherTimings {
            quiet_period: Duration::from_millis(300),
            maximum_batch_delay: Duration::from_secs(2),
        }
    }
}

/// The running watcher. Dropping it stops the notify watcher, which closes the event channel and
/// ends the batching thread.
pub struct BookWatcher {
    _watcher: notify::RecommendedWatcher,
}

/// Watch the currently open book, replacing any previous watcher. A failure is returned for the
/// caller to log: the book stays open and usable without live external-change detection.
pub fn start_for_open_book(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    // Drop the old watcher first so two never feed events for different books at once.
    *lock_file_watcher(&state) = None;
    let book_root = lock_book(&state.book)
        .as_ref()
        .map(|book| book.root.clone())
        .ok_or_else(|| "no book is open".to_string())?;
    // FSEvents reports canonical paths (`/private/var/...` for `/var/...`); relative paths are
    // taken against both spellings of the root.
    let canonical_book_root =
        std::fs::canonicalize(&book_root).unwrap_or_else(|_| book_root.clone());
    let (event_sender, event_receiver) = mpsc::channel::<notify::Result<notify::Event>>();
    let mut watcher = notify::recommended_watcher(move |event| {
        // The receiver is gone only once the thread exited; nothing to deliver to.
        let _ = event_sender.send(event);
    })
    .map_err(|error| format!("start file watcher: {error}"))?;
    watcher
        .watch(&book_root, RecursiveMode::Recursive)
        .map_err(|error| format!("watch book folder: {error}"))?;
    let thread_app = app.clone();
    let roots = WatchedRoots {
        book_root: book_root.clone(),
        canonical_book_root,
    };
    std::thread::Builder::new()
        .name("syllepsis-book-watcher".into())
        .spawn(move || {
            process_event_batches(
                &event_receiver,
                &roots,
                &BookWatcherTimings::default(),
                |relative_paths| {
                    let state = thread_app.state::<AppState>();
                    if let Some(payload) =
                        apply_external_changes(&state, &roots.book_root, relative_paths)
                    {
                        if let Err(error) = thread_app.emit(NOTES_CHANGED_EXTERNALLY_EVENT, payload)
                        {
                            tracing::warn!(error = %error, "failed to emit notes-changed-externally");
                        }
                    }
                },
            )
        })
        .map_err(|error| format!("start file watcher thread: {error}"))?;
    *lock_file_watcher(&state) = Some(BookWatcher { _watcher: watcher });
    Ok(())
}

/// Start watching after a book was opened or created; a failure is logged, not fatal.
pub fn start_for_open_book_or_log(app: &AppHandle) {
    if let Err(error) = start_for_open_book(app) {
        tracing::warn!(error = %error, "external change watcher not started");
    }
}

pub fn stop(state: &AppState) {
    *lock_file_watcher(state) = None;
}

fn lock_file_watcher(state: &AppState) -> std::sync::MutexGuard<'_, Option<BookWatcher>> {
    state
        .file_watcher
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct WatchedRoots {
    book_root: PathBuf,
    canonical_book_root: PathBuf,
}

impl WatchedRoots {
    fn relative_path(&self, path: &Path) -> Option<String> {
        let relative = path
            .strip_prefix(&self.canonical_book_root)
            .or_else(|_| path.strip_prefix(&self.book_root))
            .ok()?;
        let relative = relative.to_str()?.replace('\\', "/");
        (!relative.is_empty()).then_some(relative)
    }
}

/// Collect events into batches until the channel closes, handing each batch's relative paths to
/// `handle_batch`.
fn process_event_batches(
    event_receiver: &Receiver<notify::Result<notify::Event>>,
    roots: &WatchedRoots,
    timings: &BookWatcherTimings,
    mut handle_batch: impl FnMut(&BTreeSet<String>),
) {
    while let Ok(first_event) = event_receiver.recv() {
        let mut relative_paths = BTreeSet::new();
        collect_event_paths(first_event, roots, &mut relative_paths);
        let batch_started = Instant::now();
        loop {
            let remaining = timings
                .maximum_batch_delay
                .saturating_sub(batch_started.elapsed());
            if remaining.is_zero() {
                break;
            }
            match event_receiver.recv_timeout(timings.quiet_period.min(remaining)) {
                Ok(event) => collect_event_paths(event, roots, &mut relative_paths),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        if !relative_paths.is_empty() {
            handle_batch(&relative_paths);
        }
    }
}

fn collect_event_paths(
    event: notify::Result<notify::Event>,
    roots: &WatchedRoots,
    relative_paths: &mut BTreeSet<String>,
) {
    match event {
        Ok(event) => {
            relative_paths.extend(
                event
                    .paths
                    .iter()
                    .filter_map(|path| roots.relative_path(path)),
            );
        }
        Err(error) => {
            let _ = append_activity(
                &roots.book_root,
                &SyncActivityEvent::new(
                    "file_watch",
                    "error",
                    None,
                    format!("watch error: {error}"),
                ),
            );
        }
    }
}

/// Apply one batch to the open book, if it is still the watched one. Returns what to tell the
/// frontend, or `None` when nothing it shows changed.
pub(crate) fn apply_external_changes(
    state: &AppState,
    watched_book_root: &Path,
    relative_paths: &BTreeSet<String>,
) -> Option<NotesChangedExternallyPayload> {
    let book_guard = lock_book(&state.book);
    // A batch from a book that has since been closed or swapped belongs to no one.
    let book = book_guard
        .as_ref()
        .filter(|book| book.root == watched_book_root)?;
    let resolution = match resolve_external_changes(book, relative_paths) {
        Ok(resolution) => resolution,
        Err(error) => {
            tracing::warn!(error = %error, "external change batch could not be read");
            return None;
        }
    };
    if resolution.is_empty() {
        return None;
    }
    state.invalidate_derived_caches(resolution.derived_cache_scope());
    if resolution.book_wide_change {
        state.local_ai.invalidate_cached_books();
        // Category flags may now permit or forbid embedding for many notes; the stale sweep is
        // gated, so only permitted notes are queued.
        if let Err(error) = state.local_ai.enqueue_all_stale(book, false) {
            tracing::warn!(error = %error, "re-queue after external category/config change failed");
        }
    }
    for note_id in &resolution.changed_note_ids {
        queue_note_if_stale(state, book, note_id);
    }
    for (kind, relative_path) in &resolution.activity {
        let detail = if *kind == "conflict_detected" {
            "conflict copy detected"
        } else {
            "external save detected"
        };
        let _ = append_activity(
            &book.root,
            &SyncActivityEvent::new("file_watch", *kind, Some(relative_path.clone()), detail),
        );
    }
    if !resolution.note_files_changed && !resolution.book_wide_change {
        return None;
    }
    Some(NotesChangedExternallyPayload {
        book_root: book.root.display().to_string(),
        note_ids: resolution.changed_note_ids.into_iter().collect(),
        book_wide: resolution.book_wide_change,
    })
}

/// `enqueue_note` applies the privacy gate; the staleness check keeps a sync pull that brought
/// a fresh sidecar along from queueing a pointless model run.
fn queue_note_if_stale(state: &AppState, book: &syllepsis_core::storage::Book, note_id: &str) {
    let Ok(parsed_note_id) = NoteId::parse(note_id) else {
        return;
    };
    let Ok(Some(note)) = book.store.read_note_if_exists(&parsed_note_id) else {
        return;
    };
    if !note_embedding_is_stale(book, &note).unwrap_or(true) {
        return;
    }
    if let Err(error) = state
        .local_ai
        .enqueue_note(book, note_id.to_string(), false)
    {
        tracing::warn!(error = %error, note_id, "external change could not queue embedding");
    }
}
