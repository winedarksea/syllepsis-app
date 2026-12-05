//! Mounted-folder sync, sync status, and git snapshot commands.

use super::*;
use crate::book_lock::with_book;

/// Run one sync pass against a local/mounted folder (a cloud-drive mount or plain directory).
/// The folder must already exist (`LocalFolderSync::open`): a missing one is usually an unmounted
/// drive or signed-out cloud client, and creating it would sync onto the local disk instead.
#[tauri::command]
pub fn sync_to_folder(state: State<AppState>, remote_path: String) -> Result<SyncReport, String> {
    // Serialize with cloud passes (sync_lock before the book mutex; see `sync_lock`).
    let _sync_guard = acquire_sync_lock_for_user_initiated_sync(&state)?;
    with_book!(state, book, {
        let report = app::sync_to_local_folder(book, &remote_path).map_err(|e| e.to_string())?;
        book.store.refresh().map_err(|e| e.to_string())?;
        let _ = state.local_ai.enqueue_all_stale(book, false);
        state.invalidate_graph_corpus();
        Ok(report)
    })
}

/// This book's sync configuration and this device's actor identity.
#[tauri::command]
pub fn sync_status(state: State<AppState>) -> Result<SyncStatusDto, String> {
    with_book!(state, book, {
        app::sync_status(book).map_err(|e| e.to_string())
    })
}

/// The sync targets the app knows how to offer (for the settings UI). No open book required.
#[tauri::command]
pub fn sync_provider_descriptors() -> Vec<SyncProviderDescriptor> {
    app::provider_descriptors()
}

#[tauri::command]
pub fn git_status(state: State<AppState>) -> Result<git_app::GitStatusDto, String> {
    with_book!(state, book, {
        git_app::git_status(book).map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn git_init(state: State<AppState>) -> Result<git_app::GitCommandReport, String> {
    with_book!(state, book, {
        git_app::git_init(book).map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn git_stage_commit(
    state: State<AppState>,
    selected_paths: Vec<String>,
    message: String,
) -> Result<git_app::GitCommandReport, String> {
    with_book!(state, book, {
        git_app::git_stage_commit(book, &selected_paths, &message).map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn git_push(state: State<AppState>) -> Result<git_app::GitCommandReport, String> {
    with_book!(state, book, {
        git_app::git_push(book).map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn git_pull(state: State<AppState>) -> Result<git_app::GitCommandReport, String> {
    with_book!(state, book, {
        git_app::git_pull(book).map_err(|e| e.to_string())
    })
}
