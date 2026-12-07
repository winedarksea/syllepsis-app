//! Commands for deterministic long-text import preview and commit.

use tauri::{AppHandle, State};

use syllepsis_core::app::text_import::{
    self as app,
    chunks::{self, TextImportLlmChunk},
    keywords::{self, TextImportCategorySuggestion},
    TextImportCommitRequest, TextImportOptions, TextImportPreview, TextImportPreviewItem,
    TextImportReport,
};

use crate::book_lock::with_book;
use crate::commands::picked_file_localizer::{localize_picked_file, PickedFileConsumer};
use crate::state::AppState;

pub mod duplicate_check;
pub mod duplicate_check_scope;
pub mod picked_file_allowlist;
#[cfg(test)]
mod tests_picked_file_allowlist;

pub use duplicate_check::{cancel_text_import_duplicate_checks, check_text_import_duplicates};
pub use duplicate_check_scope::ImportDuplicateCheckScope;
pub use picked_file_allowlist::{install_picked_file_allowlist, PickedFileAllowlist};

/// Read a text file the user picked in a file dialog (text import and theme import). Any other
/// path is refused; see [`picked_file_allowlist`].
#[tauri::command]
pub fn read_text_import_file(
    app: AppHandle,
    picked_files: State<PickedFileAllowlist>,
    path: String,
) -> Result<String, String> {
    let local_file =
        localize_picked_file(&app, &picked_files, &path, PickedFileConsumer::Document)?;
    read_picked_text_file(&picked_files, local_file.path())
}

fn read_picked_text_file(picked_files: &PickedFileAllowlist, path: &str) -> Result<String, String> {
    let canonical_path = picked_files.require_picked_file(path)?;
    std::fs::read_to_string(canonical_path).map_err(|e| format!("read text import file: {e}"))
}

#[tauri::command]
pub fn preview_text_import(
    source_text: String,
    options: TextImportOptions,
) -> Result<TextImportPreview, String> {
    Ok(app::preview_text_import(&source_text, &options))
}

/// Deterministic keyword-based category suggestions over the current preview items.
#[tauri::command]
pub fn suggest_text_import_categories(
    items: Vec<TextImportPreviewItem>,
    max: usize,
) -> Result<Vec<TextImportCategorySuggestion>, String> {
    Ok(keywords::suggest_categories(&items, max))
}

/// Pack preview items into LLM-sized chunks (sections stay intact by construction).
#[tauri::command]
pub fn chunk_text_import_for_llm(
    items: Vec<TextImportPreviewItem>,
    max_chars: usize,
) -> Result<Vec<TextImportLlmChunk>, String> {
    Ok(chunks::chunk_items_for_llm(&items, max_chars))
}

#[tauri::command]
pub fn commit_text_import(
    app_handle: AppHandle,
    state: State<AppState>,
    request: TextImportCommitRequest,
) -> Result<TextImportReport, String> {
    with_book!(state, book, {
        let report = app::commit_text_import(book, request).map_err(|e| e.to_string())?;
        let _ = state.local_ai.enqueue_all_stale(book, false);
        // The notes are saved: losing the report to a refresh error would invite a duplicating retry.
        crate::commands::publish::refresh_git_exclusion_or_notify(
            &app_handle,
            book,
            "notes imported",
        );
        Ok(report)
    })
}
