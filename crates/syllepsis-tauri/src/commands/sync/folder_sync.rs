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
        // A pass can change categories, config and many notes at once.
        state.local_ai.invalidate_cached_books();
        let _ = state.local_ai.enqueue_all_stale(book, false);
        state.invalidate_derived_caches(crate::state::CacheScope::All);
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
    descriptors_marking_shell_wired_cloud_providers(app::provider_descriptors())
}

/// The core flags only what the core implements; this shell also wires every provider in
/// `cloud_descriptors()` through OpenDAL, so those ids are implemented in this build.
pub(super) fn descriptors_marking_shell_wired_cloud_providers(
    mut descriptors: Vec<SyncProviderDescriptor>,
) -> Vec<SyncProviderDescriptor> {
    for descriptor in &mut descriptors {
        if descriptor_for(&descriptor.id).is_ok() {
            descriptor.implemented = true;
        }
    }
    descriptors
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
