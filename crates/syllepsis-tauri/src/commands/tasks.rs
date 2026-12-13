//! Task listings for the Tasks view and the completion log (see `syllepsis_core::app::tasks`).
//! Async on a worker: each reads every note, and a sync command would hold the Android
//! WebView's JS thread.

use tauri::AppHandle;

use syllepsis_core::app::tasks;

use crate::book_lock::with_book_on_worker;

/// Every visible task (to-do kind or any status), most recently updated first. `today_date` is
/// the client's local `YYYY-MM-DD`, which `aged_out` is measured against.
#[tauri::command]
pub async fn task_list(
    app_handle: AppHandle,
    today_date: String,
) -> Result<Vec<tasks::TaskEntry>, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        tasks::task_list(book, &today_date).map_err(|e| e.to_string())
    })
    .await
}

/// Finished tasks: Done grouped by completion day (newest first), undated Done, and Cancelled.
#[tauri::command]
pub async fn completion_log(
    app_handle: AppHandle,
    today_date: String,
) -> Result<tasks::CompletionLog, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        tasks::completion_log(book, &today_date).map_err(|e| e.to_string())
    })
    .await
}
