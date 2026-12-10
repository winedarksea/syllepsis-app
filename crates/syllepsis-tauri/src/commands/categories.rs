//! Commands for category CRUD.

use tauri::{AppHandle, State};

use syllepsis_core::app::commands as app;
use syllepsis_core::app::search::{self, CategoryEmbeddingStats};
use syllepsis_core::model::Category;

use crate::book_lock::{with_book, with_book_on_worker};
use crate::state::AppState;

/// All categories defined in the open book, each with its resolved `hidden_in_lists`.
#[tauri::command]
pub async fn all_categories(app_handle: AppHandle) -> Result<Vec<app::CategoryListing>, String> {
    with_book_on_worker(app_handle, |_, _, book| {
        app::category_listings(book).map_err(|e| e.to_string())
    })
    .await
}

/// Create or overwrite a category.
#[tauri::command]
pub fn create_category(state: State<AppState>, category: Category) -> Result<(), String> {
    with_book!(state, book, {
        app::create_category(book, category).map_err(|e| e.to_string())?;
        // Overwriting can change the exclude flag or the parent (withholding is inherited).
        crate::commands::publish::refresh_git_exclusion_after_flag_change(book)?;
        Ok(())
    })
}

/// Delete an unused category.
#[tauri::command]
pub fn delete_category(
    app_handle: AppHandle,
    state: State<AppState>,
    name: String,
) -> Result<(), String> {
    with_book!(state, book, {
        app::delete_category(book, &name).map_err(|e| e.to_string())?;
        // Withholding is inherited through category structure, so re-derive it after the change.
        crate::commands::publish::refresh_git_exclusion_or_notify(
            &app_handle,
            book,
            "category deleted",
        );
        Ok(())
    })
}

/// Embedding coverage stats for a single category.
#[tauri::command]
pub async fn category_embedding_stats(
    app_handle: AppHandle,
    name: String,
) -> Result<CategoryEmbeddingStats, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        search::category_embedding_stats(book, &name).map_err(|e| e.to_string())
    })
    .await
}
