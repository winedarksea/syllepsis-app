//! Mounted-folder sync, sync status, and git snapshot commands.

use super::*;
use crate::book_lock::{run_on_worker, with_book, with_book_on_worker};
use syllepsis_core::sync::DeletionOverride;

/// Run one sync pass against a local/mounted folder (a cloud-drive mount or plain directory).
/// The folder must already exist (`LocalFolderSync::open`): a missing one is usually an unmounted
/// drive or signed-out cloud client, and creating it would sync onto the local disk instead.
/// `deletion_override` is the user's answer to an earlier mass-deletion refusal for this folder.
///
/// On a worker: it waits up to two minutes for a running cloud pass (`sync_lock`), and a sync
/// command waiting there holds the WebView's JS thread on Android for the whole wait.
#[tauri::command]
pub async fn sync_to_folder(
    app_handle: AppHandle,
    remote_path: String,
    deletion_override: DeletionOverride,
) -> Result<SyncReport, SyncPassFailure> {
    run_on_worker(app_handle, move |app_handle, state| {
        Ok(sync_to_folder_blocking(
            app_handle,
            state,
            &remote_path,
            deletion_override,
        ))
    })
    .await?
}

fn sync_to_folder_blocking(
    app_handle: &AppHandle,
    state: &AppState,
    remote_path: &str,
    deletion_override: DeletionOverride,
) -> Result<SyncReport, SyncPassFailure> {
    // Serialize with cloud passes (sync_lock before the book mutex; see `sync_lock`).
    let _sync_guard = acquire_sync_lock_for_user_initiated_sync(state)?;
    let guard = crate::book_lock::lock_book(&state.book);
    let book = guard
        .as_ref()
        .ok_or_else(|| "no book is open".to_string())?;
    let report = app::sync_to_local_folder(book, remote_path, deletion_override)?;
    // The pass's writes have committed, so the index re-read and exclusion refresh report a
    // failure as a notice instead of failing the command; the cache work below runs anyway.
    let git_exclusion_refresh_failure =
        crate::commands::publish::refresh_index_then_git_exclusion_after_committed_writes(
            book,
            "sync finished",
        );
    // A pass can change categories, config and many notes at once.
    state.local_ai.invalidate_cached_books();
    let _ = state.local_ai.enqueue_all_stale(book, false);
    state.invalidate_derived_caches(crate::state::CacheScope::All);
    if let Some(message) = git_exclusion_refresh_failure {
        crate::commands::publish::notify_git_exclusion_refresh_failed(
            app_handle, &book.root, message,
        );
    }
    Ok(report)
}

/// Forget this device's sync state for `provider` (`local_folder` or a cloud provider id) in the
/// open book: the next pass treats both sides as new and never deletes. Waits for any running
/// pass, which would otherwise save its state back; on a worker for the same reason as
/// [`sync_to_folder`].
#[tauri::command]
pub async fn forget_sync_state(
    app_handle: AppHandle,
    provider: String,
) -> Result<app::ForgetSyncStateReport, String> {
    run_on_worker(app_handle, move |_, state| {
        forget_sync_state_blocking(state, &provider)
    })
    .await
}

pub(super) fn forget_sync_state_blocking(
    state: &AppState,
    provider: &str,
) -> Result<app::ForgetSyncStateReport, String> {
    let _sync_guard = acquire_sync_lock_for_user_initiated_sync(state)?;
    with_book!(state, book, {
        let report = app::forget_sync_state(book, provider).map_err(|e| e.to_string())?;
        // The refusal was planned from the forgotten state; the next pass plans afresh.
        state
            .pending_mass_deletion_refusals
            .clear(provider, &book.metadata.book_id);
        Ok(report)
    })
}

/// This book's sync configuration and this device's actor identity.
#[tauri::command]
pub async fn sync_status(app_handle: AppHandle) -> Result<SyncStatusDto, String> {
    with_book_on_worker(app_handle, |_, _, book| {
        app::sync_status(book).map_err(|e| e.to_string())
    })
    .await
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
pub async fn git_status(app_handle: AppHandle) -> Result<git_app::GitStatusDto, String> {
    with_book_on_worker(app_handle, |_, _, book| {
        git_app::git_status(book).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub fn git_pull(state: State<AppState>) -> Result<git_app::GitCommandReport, String> {
    with_book!(state, book, {
        git_app::git_pull(book).map_err(|e| e.to_string())
    })
}
