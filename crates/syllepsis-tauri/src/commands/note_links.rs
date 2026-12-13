//! Links between notes: the "Linked from" list (`syllepsis_core::app::note_backlinks`).

use syllepsis_core::app::note_backlinks::{note_backlinks as core_note_backlinks, NoteBacklink};

use crate::book_lock::with_book_on_worker;

/// The notes whose bodies link to `id` (note links and legacy `@<id>` mentions, merges followed),
/// each with the sentence that links. Scans every note, so it runs on a worker (Android: off the
/// WebView's JS thread).
#[tauri::command]
pub async fn note_backlinks(
    app_handle: tauri::AppHandle,
    id: String,
) -> Result<Vec<NoteBacklink>, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        core_note_backlinks(book, &id).map_err(|e| e.to_string())
    })
    .await
}
