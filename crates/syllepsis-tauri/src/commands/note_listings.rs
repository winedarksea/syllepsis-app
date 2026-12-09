//! Bodyless whole-book listings (see `syllepsis_core::app::commands::note_listings`). Async on a
//! worker: each reads every note, and a sync command would hold the Android WebView's JS thread.

use tauri::AppHandle;

use syllepsis_core::app::commands as app;

use crate::book_lock::with_book_on_worker;

/// Every visible note's id, title, summary, first body line, prior and classification, in
/// `list_notes` order. For `@note` autocomplete and the position picker.
#[tauri::command]
pub async fn list_note_titles(app_handle: AppHandle) -> Result<Vec<app::NoteTitleEntry>, String> {
    with_book_on_worker(app_handle, |_, _, book| {
        app::list_note_titles(book).map_err(|e| e.to_string())
    })
    .await
}

/// The book's notes in Book View order (id, title, summary line) for Prev/Next. The frontend
/// caches it and fetches it off the note-switch path.
#[tauri::command]
pub async fn book_order(app_handle: AppHandle) -> Result<Vec<app::NoteNeighborSummary>, String> {
    with_book_on_worker(app_handle, |_, _, book| {
        app::book_order(book).map_err(|e| e.to_string())
    })
    .await
}
