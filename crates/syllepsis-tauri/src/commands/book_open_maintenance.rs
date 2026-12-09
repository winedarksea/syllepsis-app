//! Whole-book housekeeping that open_book starts but need not wait for.
//!
//! Each pass reads every note; on a low-end phone (Galaxy A03s, 1.5k notes) running them under
//! the book mutex made opening take ~9 s, with the UI's first reads queued behind them. They run
//! here on a private handle instead, as the watcher's re-queue sweep does, so the mutex is free
//! as soon as the book is installed. Only passes that are safe to race user edits belong here:
//! the orphan sweep skips assets younger than its sync grace window (a just-inserted image), and
//! the embedding enqueue is idempotent. Unused bare categories are only *found* here; deleting
//! them is queued as a job under the book lock (`deferred_category_cleanup`), because a save racing
//! this private handle could start using one. That also collects categories left unused by edits
//! made outside the app, which editor saves no longer sweep. Privacy passes (trash purge, index
//! prune) stay on the open path so nothing the user locked is searchable once the book is open.

use std::path::PathBuf;

use syllepsis_core::storage::Book;
use tauri::{AppHandle, Manager};

use crate::commands::deferred_category_cleanup::schedule_deferred_category_cleanup;
use crate::state::AppState;

pub(crate) fn spawn_deferred_open_maintenance(
    app: &AppHandle,
    book_root: PathBuf,
    models_root: PathBuf,
) {
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("book-open-maintenance".into())
        .spawn(move || {
            let book = match Book::open(&book_root) {
                Ok(book) => book.with_models_root(models_root),
                Err(error) => {
                    tracing::warn!(error = %error, "deferred open maintenance could not open the book");
                    return;
                }
            };
            if let Err(error) = syllepsis_core::app::image_assets::delete_orphaned_assets(&book) {
                tracing::warn!(error = %error, "orphan asset sweep after open failed");
            }
            let state = app.state::<AppState>();
            if let Err(error) = state.local_ai.enqueue_all_stale(&book, true) {
                tracing::warn!(error = %error, "embedding enqueue after open failed");
            }
            match syllepsis_core::app::commands::unused_default_category_names(&book) {
                Ok(unused) if !unused.is_empty() => schedule_deferred_category_cleanup(&app),
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(error = %error, "unused-category scan after open failed");
                }
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(error = %error, "could not start deferred open maintenance");
    }
}
