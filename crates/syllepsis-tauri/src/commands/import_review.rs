//! Import review progress for Notebox ▸ This import and "Resume review" (see
//! `syllepsis_core::app::import_batches`). Async on a worker: it reads every note, and a sync
//! command would hold the Android WebView's JS thread.

use tauri::AppHandle;

use syllepsis_core::app::import_batches::{self, ImportBatchSummary};

use crate::book_lock::with_book_on_worker;

/// Every import batch in the open book with its review progress, newest first.
#[tauri::command]
pub async fn import_batches(app_handle: AppHandle) -> Result<Vec<ImportBatchSummary>, String> {
    with_book_on_worker(app_handle, move |_, state, book| {
        import_batches::import_batches(book, &state.search_cache).map_err(|e| e.to_string())
    })
    .await
}
