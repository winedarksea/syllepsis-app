//! Watches the open book's folder for changes made by other programs (an external editor, a
//! sync client, another device's sidecars) and keeps the app consistent with them (decision 9):
//!
//! - a note file: derived caches are invalidated, the note is queued for embedding when it may
//!   be embedded and its sidecar is stale, and open views are told to refresh;
//! - an `_embeddings/*.svec` file: derived caches are invalidated;
//! - `_categories/` or `_config.yaml`: everything is invalidated, the local-AI worker reopens its
//!   cached book, stale notes are re-queued, and open views refresh;
//! - an external `_config.yaml` edit is also adopted as the open book's live config (and config
//!   revision), so Settings shows it and a settings save made against the old file is refused;
//! - `_derived/`, `_sync/`, `_crdt/` and temp files are ignored.
//!
//! The app's own writes are recognised by content (`FsNoteStore::is_own_write`) and skipped, so a
//! save neither reloads the editor that made it nor queues a second embed; the worker's own
//! sidecar writes only invalidate caches, so nothing loops.
//!
//! A rescan flag from the OS (events were dropped) or a whole-folder event takes the book-wide
//! path: index rescan, everything invalidated, stale notes re-queued, every view refreshed.
//!
//! Started from every command that opens or creates a book, replacing the previous book's
//! watcher. Events are batched (`sync.external_change_watcher` in the book config) on a thread
//! of their own, so the notify callback never takes the book lock.

mod apply;
mod classify;
mod resolve;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_assets;
#[cfg(test)]
mod tests_batching;
#[cfg(test)]
mod tests_config;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use notify::{RecursiveMode, Watcher};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use syllepsis_core::config::ExternalChangeWatcherConfig;
use syllepsis_core::storage::layout;
use syllepsis_core::sync::{append_activity, SyncActivityEvent};

use crate::book_lock::lock_book;
use crate::state::AppState;
pub(crate) use apply::{apply_external_changes, EventBatch};

/// Tells open views which notes changed outside the app. Mirrored in
/// `frontend/src/lib/useNotesChangedExternally.ts`.
pub const NOTES_CHANGED_EXTERNALLY_EVENT: &str = "notes-changed-externally";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NotesChangedExternallyPayload {
    pub book_root: String,
    pub note_ids: Vec<String>,
    /// Categories or config changed: every view should refresh, not only those showing
    /// `note_ids`.
    pub book_wide: bool,
    /// `_config.yaml` no longer matches what Settings may show: the open book adopted a changed
    /// file, or the file stopped (or resumed) parsing. Settings refetches the config, whose
    /// `config_file_error` says when the file on disk is unparseable.
    pub config_changed: bool,
}

/// Batching for watcher events, from the book's `sync.external_change_watcher` config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookWatcherTimings {
    /// A batch closes after this long without a new event.
    pub quiet_period: Duration,
    /// ...or after this long in total, so a continuous stream of writes still gets handled.
    pub maximum_batch_delay: Duration,
}

impl BookWatcherTimings {
    pub fn from_config(config: &ExternalChangeWatcherConfig) -> Self {
        BookWatcherTimings {
            quiet_period: Duration::from_millis(config.quiet_period_milliseconds),
            maximum_batch_delay: Duration::from_millis(config.maximum_batch_delay_milliseconds),
        }
    }
}

/// The running watcher: the notify watcher plus the thread that batches its events.
pub struct BookWatcher {
    watcher: notify::RecommendedWatcher,
    batch_thread: JoinHandle<()>,
    /// Set before the watcher is dropped. The batch thread then skips further work, its stale
    /// sweep stops between notes, and its exit is not mistaken for the watcher dying.
    stop_requested: Arc<AtomicBool>,
}

impl BookWatcher {
    /// Stop delivering events: dropping the notify watcher closes the channel, so a batch still
    /// being collected is discarded. Returns the batch thread, which finishes any batch it is
    /// applying (cut short by `stop_requested`).
    fn request_stop(self) -> JoinHandle<()> {
        self.stop_requested.store(true, Ordering::SeqCst);
        drop(self.watcher);
        self.batch_thread
    }
}

/// Watch the currently open book, replacing any previous watcher. A failure is returned for the
/// caller to log: the book stays open and usable without live external-change detection.
pub fn start_for_open_book(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    // Stop the old watcher first so two never feed events for different books at once.
    stop(&state);
    let (book_root, timings) = lock_book(&state.book)
        .as_ref()
        .map(|book| {
            (
                book.root.clone(),
                BookWatcherTimings::from_config(&book.config.sync.external_change_watcher),
            )
        })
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
    let stop_requested = Arc::new(AtomicBool::new(false));
    let thread_stop_requested = Arc::clone(&stop_requested);
    let batch_thread = std::thread::Builder::new()
        .name("syllepsis-book-watcher".into())
        .spawn(move || {
            process_event_batches(&event_receiver, &roots, &timings, |batch| {
                let state = thread_app.state::<AppState>();
                let payload =
                    apply_external_changes(&state, &roots.book_root, batch, &thread_stop_requested);
                if let Some(payload) = payload {
                    if let Err(error) = thread_app.emit(NOTES_CHANGED_EXTERNALLY_EVENT, payload) {
                        tracing::warn!(error = %error, "failed to emit notes-changed-externally");
                    }
                }
            });
            if !thread_stop_requested.load(Ordering::SeqCst) {
                // The channel closed without anyone stopping this watcher (its backend died):
                // nothing reports outside edits any more, so the search cache must not trust
                // itself.
                tracing::warn!("book watcher stopped unexpectedly; search cache revalidates");
                thread_app
                    .state::<AppState>()
                    .search_cache
                    .set_external_changes_unwatched(true);
            }
        })
        .map_err(|error| format!("start file watcher thread: {error}"))?;
    let previous = lock_file_watcher(&state).replace(BookWatcher {
        watcher,
        batch_thread,
        stop_requested,
    });
    // A concurrent start may have installed a watcher since `stop` above; never leak it running.
    if let Some(previous) = previous {
        drop(previous.request_stop());
    }
    state.search_cache.set_external_changes_unwatched(false);
    Ok(())
}

/// Start watching after a book was opened or created; a failure is logged, not fatal.
pub fn start_for_open_book_or_log(app: &AppHandle) {
    if let Err(error) = start_for_open_book(app) {
        tracing::warn!(error = %error, "external change watcher not started");
    }
}

/// Stop the watcher without waiting for its batch thread, which finishes on its own (a batch for
/// a book that is no longer open is dropped, and its sweep stops between notes). Safe on the UI
/// thread. Until a watcher runs again, nothing reports other programs' edits, so the search
/// cache stops trusting itself and rebuilds per call.
pub fn stop(state: &AppState) {
    state.search_cache.set_external_changes_unwatched(true);
    let running = lock_file_watcher(state).take();
    if let Some(running) = running {
        // Detached: the thread exits once its current batch (if any) is done.
        drop(running.request_stop());
    }
}

/// [`stop`], then wait for the batch thread, so nothing writes into the book folder afterwards
/// (before deleting it). Blocks: call off the UI thread and without holding the book mutex,
/// which an in-flight batch needs to finish.
pub fn stop_and_wait(state: &AppState) {
    state.search_cache.set_external_changes_unwatched(true);
    let running = lock_file_watcher(state).take();
    if let Some(running) = running {
        if running.request_stop().join().is_err() {
            tracing::error!("book watcher batch thread panicked");
        }
    }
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
    /// `Some("")` for the book root itself.
    fn relative_path(&self, path: &Path) -> Option<String> {
        let relative = path
            .strip_prefix(&self.canonical_book_root)
            .or_else(|_| path.strip_prefix(&self.book_root))
            .ok()?;
        Some(relative.to_str()?.replace('\\', "/"))
    }
}

/// Collect events into batches until the channel closes, handing each batch to `handle_batch`.
/// A panicking batch is logged and the thread keeps serving, as the local-AI lanes do.
fn process_event_batches(
    event_receiver: &Receiver<notify::Result<notify::Event>>,
    roots: &WatchedRoots,
    timings: &BookWatcherTimings,
    mut handle_batch: impl FnMut(&EventBatch),
) {
    while let Ok(first_event) = event_receiver.recv() {
        let mut batch = EventBatch::default();
        collect_event(first_event, roots, &mut batch);
        let batch_started = Instant::now();
        loop {
            let remaining = timings
                .maximum_batch_delay
                .saturating_sub(batch_started.elapsed());
            if remaining.is_zero() {
                break;
            }
            match event_receiver.recv_timeout(timings.quiet_period.min(remaining)) {
                Ok(event) => collect_event(event, roots, &mut batch),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        if batch.is_empty() {
            continue;
        }
        if catch_unwind(AssertUnwindSafe(|| handle_batch(&batch))).is_err() {
            tracing::error!("book watcher batch panicked; later batches are still handled");
        }
    }
}

fn collect_event(
    event: notify::Result<notify::Event>,
    roots: &WatchedRoots,
    batch: &mut EventBatch,
) {
    let event = match event {
        Ok(event) => event,
        Err(error) => {
            // Events may have been lost: rescan, which also drops every derived cache.
            batch.needs_full_rescan = true;
            let _ = append_activity(
                &roots.book_root,
                &SyncActivityEvent::new(
                    "file_watch",
                    "error",
                    None,
                    format!("watch error: {error}"),
                ),
            );
            return;
        }
    };
    if event.need_rescan() {
        batch.needs_full_rescan = true;
    }
    if is_read_only_access(&event.kind) {
        return;
    }
    for path in &event.paths {
        let Some(relative_path) = roots.relative_path(path) else {
            continue;
        };
        if path.is_dir() || is_vanished_folder(&event.kind, path) {
            if folder_may_hold_notes_or_categories(&relative_path) {
                batch.needs_full_rescan = true;
            }
        } else if !relative_path.is_empty() {
            batch.relative_paths.insert(relative_path);
        }
    }
}

/// inotify (Linux, Android) reports reads: opening a file or listing a folder, and closing it
/// unwritten. FSEvents (macOS) never does. Treating a read as a change loops: the app reads the
/// book, the watcher reports an outside change, views remount and read again (seen on Android as
/// views flickering several times a second). Only a close after writing can mean new content.
fn is_read_only_access(kind: &notify::EventKind) -> bool {
    use notify::event::{AccessKind, AccessMode};
    matches!(kind, notify::EventKind::Access(access) if *access != AccessKind::Close(AccessMode::Write))
}

/// A removed or renamed-away path that has no extension is almost certainly a folder: it is no
/// longer on disk to ask, and every file the watcher acts on has one (`.md`, `.svec`, `.yaml`).
fn is_vanished_folder(kind: &notify::EventKind, path: &Path) -> bool {
    use notify::event::{ModifyKind, RemoveKind};
    let removed_or_renamed = match kind {
        notify::EventKind::Remove(RemoveKind::Folder) => return true,
        notify::EventKind::Remove(_) | notify::EventKind::Modify(ModifyKind::Name(_)) => true,
        _ => false,
    };
    removed_or_renamed && path.extension().is_none() && !path.exists()
}

/// A folder event under a note folder (or `_categories/`, or the book root) may stand for any
/// number of files inside it. Reserved folders the app writes itself never do.
fn folder_may_hold_notes_or_categories(relative_path: &str) -> bool {
    let first_component = relative_path.split('/').next().unwrap_or("");
    relative_path.is_empty()
        || first_component == layout::CATEGORIES_DIR
        || !(layout::is_reserved_dir(first_component) || first_component.starts_with('.'))
}
