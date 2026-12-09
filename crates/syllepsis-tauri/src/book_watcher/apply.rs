//! Applies one batch of watcher events to the app: derived caches, re-embedding, the activity
//! log, and what to tell the frontend.
//!
//! The book mutex is held only while the batch is resolved against the open book (own-write
//! checks and, when files appeared or vanished, one index rescan, which list views need). The
//! slower follow-up, queueing embeddings, runs after it is released so UI commands are not
//! frozen behind a whole-book stale sweep.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use syllepsis_core::embeddings::image_source::image_note_ids_for_asset_paths;
use syllepsis_core::embeddings::{
    note_embedding_is_stale, note_embedding_is_stale_in, EmbeddingFreshnessContext,
};
use syllepsis_core::id::NoteId;
use syllepsis_core::storage::{Book, ConfigReloadOutcome};
use syllepsis_core::sync::{append_activity, SyncActivityEvent};

use super::resolve::{resolve_external_changes, resolve_full_rescan, ExternalChangeResolution};
use super::NotesChangedExternallyPayload;
use crate::book_lock::lock_book;
use crate::state::{AppState, CacheScope};

/// One closed batch of watcher events.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct EventBatch {
    /// Book-relative, `/`-separated paths of changed files.
    pub(crate) relative_paths: BTreeSet<String>,
    /// The OS dropped events (FSEvents `MUST_SCAN_SUBDIRS`, notify `Flag::Rescan`) or reported a
    /// whole folder, as after a large git pull or sync: individual paths cannot be trusted, so
    /// the whole book is rescanned.
    pub(crate) needs_full_rescan: bool,
}

impl EventBatch {
    pub(crate) fn is_empty(&self) -> bool {
        self.relative_paths.is_empty() && !self.needs_full_rescan
    }
}

/// Apply one batch to the open book, if it is still the watched one. Returns what to tell the
/// frontend, or `None` when nothing it shows changed.
/// `stop_requested` is the watcher's stop flag: a batch arriving after it is set is dropped, and
/// the stale sweep gives up between notes.
pub(crate) fn apply_external_changes(
    state: &AppState,
    watched_book_root: &Path,
    batch: &EventBatch,
    stop_requested: &AtomicBool,
) -> Option<NotesChangedExternallyPayload> {
    if stop_requested.load(Ordering::SeqCst) {
        return None;
    }
    let (resolution, models_root, config_changed) = {
        let mut book_guard = lock_book(&state.book);
        // A batch from a book that has since been closed or swapped belongs to no one.
        let book = book_guard
            .as_mut()
            .filter(|book| book.root == watched_book_root)?;
        let resolved = if batch.needs_full_rescan {
            resolve_full_rescan(book)
        } else {
            resolve_external_changes(book, &batch.relative_paths)
        };
        let mut resolution = match resolved {
            Ok(resolution) => resolution,
            Err(error) => {
                tracing::warn!(error = %error, "external change batch could not be read");
                return None;
            }
        };
        // Before the emptiness check: a config batch that only looks like the app's own write
        // can still differ from the live config (see `config_file_may_have_changed`).
        let config_changed =
            resolution.config_file_may_have_changed && reconcile_config_with_file(book);
        // A reloaded config may change every note's effective flags, whoever wrote the bytes.
        resolution.book_wide_change |= config_changed;
        if resolution.is_empty() {
            return None;
        }
        state.invalidate_derived_caches(resolution.derived_cache_scope());
        (
            resolution,
            book.models_root().map(Path::to_path_buf),
            config_changed,
        )
    };
    record_activity(watched_book_root, &resolution);
    if resolution.book_wide_change {
        state.local_ai.invalidate_cached_books();
        requeue_stale_notes_off_lock(state, watched_book_root, models_root, stop_requested);
    } else {
        for note_id in &resolution.changed_note_ids {
            queue_note_if_stale(state, watched_book_root, note_id);
        }
        // A book-wide sweep already covers every picture; otherwise map the changed files.
        queue_pictures_of_changed_assets_off_lock(
            state,
            watched_book_root,
            models_root,
            &resolution.changed_asset_paths,
            stop_requested,
        );
    }
    if !resolution.note_files_changed && !resolution.book_wide_change {
        return None;
    }
    Some(NotesChangedExternallyPayload {
        book_root: watched_book_root.display().to_string(),
        note_ids: resolution.changed_note_ids.into_iter().collect(),
        book_wide: resolution.book_wide_change,
        config_changed,
    })
}

/// Bring the live config, its revision and its readability in line with `_config.yaml`. Returns
/// whether Settings should refetch: the config was adopted, or the file became unparseable (the
/// DTO then carries the reason and saves are refused) or parseable again.
fn reconcile_config_with_file(book: &mut Book) -> bool {
    match book.reload_config_if_changed_on_disk() {
        Ok(ConfigReloadOutcome::Unchanged) => false,
        Ok(ConfigReloadOutcome::Reloaded) => true,
        Ok(ConfigReloadOutcome::Unparseable(reason)) => {
            tracing::warn!(reason = %reason, "external _config.yaml edit does not parse");
            true
        }
        Err(error) => {
            tracing::warn!(error = %error, "_config.yaml could not be read after a change");
            false
        }
    }
}

fn record_activity(book_root: &Path, resolution: &ExternalChangeResolution) {
    for (kind, relative_path) in &resolution.activity {
        let detail = if *kind == "conflict_detected" {
            "conflict copy detected"
        } else {
            "external save detected"
        };
        let _ = append_activity(
            book_root,
            &SyncActivityEvent::new("file_watch", *kind, Some(relative_path.clone()), detail),
        );
    }
}

/// Category flags (or a rescan) may now permit or forbid embedding for many notes. The stale
/// sweep reads every note, so it runs on a private handle instead of under the app's book mutex;
/// it is gated, so only permitted notes are queued.
fn requeue_stale_notes_off_lock(
    state: &AppState,
    book_root: &Path,
    models_root: Option<PathBuf>,
    stop_requested: &AtomicBool,
) {
    let Some(models_root) = models_root else {
        return;
    };
    if stop_requested.load(Ordering::SeqCst) {
        return;
    }
    let sweep_book = match Book::open(book_root) {
        Ok(book) => book.with_models_root(models_root),
        Err(error) => {
            tracing::warn!(error = %error, "re-queue after an external book-wide change failed");
            return;
        }
    };
    if let Err(error) =
        state
            .local_ai
            .enqueue_all_stale_until_stopped(&sweep_book, false, stop_requested)
    {
        tracing::warn!(error = %error, "re-queue after an external book-wide change failed");
    }
}

/// Picture/Drawing notes whose image file changed: drop them from derived caches (their stored
/// image vector no longer counts) and queue the stale ones. Like the book-wide sweep, this walks
/// the assets and reads every note on a private handle, never under the app's book mutex, with
/// one freshness context for the whole batch. A failure skips only this step: the batch's note
/// changes were applied already.
fn queue_pictures_of_changed_assets_off_lock(
    state: &AppState,
    book_root: &Path,
    models_root: Option<PathBuf>,
    changed_asset_paths: &BTreeSet<String>,
    stop_requested: &AtomicBool,
) {
    let Some(models_root) = models_root.filter(|_| !changed_asset_paths.is_empty()) else {
        return;
    };
    let mapped = Book::open(book_root).and_then(|book| {
        let book = book.with_models_root(models_root);
        let note_ids = image_note_ids_for_asset_paths(&book, changed_asset_paths)?;
        Ok((book, note_ids))
    });
    let (book, note_ids) = match mapped {
        Ok(mapped) => mapped,
        Err(error) => {
            tracing::warn!(error = %error, "changed image files could not be matched to notes");
            return;
        }
    };
    if note_ids.is_empty() {
        return;
    }
    state.invalidate_derived_caches(CacheScope::for_note_ids(
        note_ids.iter().map(|note_id| note_id.as_str()),
    ));
    let freshness = EmbeddingFreshnessContext::for_book(&book);
    for note_id in note_ids {
        if stop_requested.load(Ordering::SeqCst) {
            return;
        }
        let Ok(Some(note)) = book.store.read_note_if_exists(&note_id) else {
            continue;
        };
        if !note_embedding_is_stale_in(&book, &note, &freshness).unwrap_or(true) {
            continue;
        }
        if let Err(error) = state
            .local_ai
            .enqueue_note(&book, note_id.to_string(), false)
        {
            tracing::warn!(error = %syllepsis_core::log_redaction::loggable(&error), note_id = %syllepsis_core::log_redaction::loggable(&note_id), "changed image could not queue embedding");
        }
    }
}

/// `enqueue_note` applies the privacy gate; the staleness check keeps a sync pull that brought
/// a fresh sidecar along from queueing a pointless model run. Takes the book mutex per note, so
/// a large batch never holds it for long.
fn queue_note_if_stale(state: &AppState, watched_book_root: &Path, note_id: &str) {
    let Ok(parsed_note_id) = NoteId::parse(note_id) else {
        return;
    };
    let book_guard = lock_book(&state.book);
    let Some(book) = book_guard
        .as_ref()
        .filter(|book| book.root == watched_book_root)
    else {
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
        tracing::warn!(error = %syllepsis_core::log_redaction::loggable(&error), note_id = %syllepsis_core::log_redaction::loggable(&note_id), "external change could not queue embedding");
    }
}
