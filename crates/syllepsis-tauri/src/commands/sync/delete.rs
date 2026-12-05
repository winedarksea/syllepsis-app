//! Deleting the current notebook and cleaning up its cloud copies (the human-readable
//! `/Syllepsis/{name}-{id8}/` folder and the legacy `syllepsis-sync/books/{book_id}/` prefix).

use super::*;
use crate::book_lock::lock_book;
use syllepsis_core::sync::{is_containable_segment, ManagedObjectListDepth};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteBookCloudCleanupOutcome {
    pub provider: String,
    pub attempted: bool,
    pub connected: bool,
    pub deleted_object_count: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteCurrentBookReport {
    pub book_name: String,
    pub book_path: String,
    pub cloud_cleanup: Vec<DeleteBookCloudCleanupOutcome>,
}

#[tauri::command]
pub fn delete_current_book(
    app: AppHandle,
    state: State<AppState>,
    expected_book_name: String,
) -> Result<DeleteCurrentBookReport, String> {
    // Held for the whole delete: an in-flight sync pass could otherwise re-upload the folder we
    // just removed from the cloud. Taken here, not in `delete_cloud_book_prefix`, because the
    // upload pass calls that while already holding the (non-re-entrant) lock.
    let _sync_guard = acquire_sync_lock_for_user_initiated_sync(&state)?;
    let (book_name, book_path, book_id, book_root, human_readable_remote_root) = {
        let guard = lock_book(&state.book);
        let book = guard
            .as_ref()
            .ok_or_else(|| "no book is open".to_string())?;
        (
            book.metadata.name.clone(),
            book.root.display().to_string(),
            book.metadata.book_id.clone(),
            book.root.clone(),
            cloud_book_sync_root(book),
        )
    };

    if expected_book_name != book_name {
        return Err("confirmation did not match the current notebook name".to_string());
    }

    let cloud_cleanup = delete_cloud_copies_for_providers_with_sync_state(
        &state,
        &book_root,
        &book_id,
        &human_readable_remote_root,
    );

    *state.file_watcher.lock().unwrap() = None;
    crate::commands::book::forget_tracked_book(app, book_path.clone())?;
    fs::remove_dir_all(&book_root)
        .map_err(|error| format!("delete notebook folder from disk: {error}"))?;
    *lock_book(&state.book) = None;
    state.invalidate_llm_service();

    Ok(DeleteCurrentBookReport {
        book_name,
        book_path,
        cloud_cleanup,
    })
}

fn delete_cloud_copies_for_providers_with_sync_state(
    state: &AppState,
    book_root: &Path,
    book_id: &str,
    human_readable_remote_root: &str,
) -> Vec<DeleteBookCloudCleanupOutcome> {
    cloud_providers_with_sync_state_for_book(book_root)
        .into_iter()
        .map(|provider| {
            let connected = match credentials_for(state, &provider) {
                Ok(_) => true,
                Err(error) if error == format!("{provider} is not connected") => false,
                Err(error) => {
                    return DeleteBookCloudCleanupOutcome {
                        provider,
                        attempted: false,
                        connected: false,
                        deleted_object_count: 0,
                        error: Some(error),
                    }
                }
            };
            if !connected {
                return DeleteBookCloudCleanupOutcome {
                    provider,
                    attempted: false,
                    connected: false,
                    deleted_object_count: 0,
                    error: None,
                };
            }
            let result = opendal_store_for(state, &provider).and_then(|mut store| {
                delete_notebook_cloud_copies(&mut store, book_id, human_readable_remote_root)
            });
            match result {
                Ok(deleted_object_count) => DeleteBookCloudCleanupOutcome {
                    provider,
                    attempted: true,
                    connected: true,
                    deleted_object_count,
                    error: None,
                },
                Err(error) => DeleteBookCloudCleanupOutcome {
                    provider,
                    attempted: true,
                    connected: true,
                    deleted_object_count: 0,
                    error: Some(error),
                },
            }
        })
        .collect()
}

/// Deletes both cloud layouts of one notebook. `human_readable_remote_root` is the
/// `cloud_book_sync_root` value (`/Syllepsis/{name}-{id8}/`); the store's root is `/`.
pub(super) fn delete_notebook_cloud_copies<S: CloudNotebookObjectStore>(
    store: &mut S,
    book_id: &str,
    human_readable_remote_root: &str,
) -> Result<usize, String> {
    // Verify before deleting anything, so a refusal leaves both layouts untouched.
    let human_readable_prefix =
        verify_human_readable_cloud_copy_is_ours(store, book_id, human_readable_remote_root)?;
    let legacy_deleted = delete_legacy_managed_cloud_objects(store, book_id)?;
    let human_readable_deleted = delete_every_object_under_prefix(store, human_readable_prefix)?;
    Ok(legacy_deleted + human_readable_deleted)
}

/// Post-upload legacy cleanup. Does NOT take `sync_lock`: the upload pass calls it while holding it.
pub(super) fn delete_cloud_book_prefix(
    state: &AppState,
    provider: &str,
    book_id: &str,
) -> Result<usize, String> {
    let mut store = opendal_store_for(state, provider)?;
    retire_legacy_managed_manifest(&mut store, book_id)
}

/// Removes only the top-level files (the manifest) of the legacy prefix, which hides it from the
/// cloud listing. Deliberately NOT recursive: `notes/{ulid}/patches/` may hold patches from a
/// device this one never imported, and an upload pass must not destroy them. Full removal
/// happens only on an explicit notebook delete.
pub(super) fn retire_legacy_managed_manifest<S: CloudNotebookObjectStore>(
    store: &mut S,
    book_id: &str,
) -> Result<usize, String> {
    let prefix = format!("syllepsis-sync/books/{book_id}/");
    let entries = store
        .list(&prefix, ManagedObjectListDepth::ImmediateChildren)
        .map_err(|error| format!("list cloud objects under {prefix}: {error}"))?;
    let mut deleted = 0_usize;
    for entry in entries.iter().filter(|entry| !entry.path.ends_with('/')) {
        store
            .delete(&entry.path)
            .map_err(|error| format!("delete cloud object {}: {error}", entry.path))?;
        deleted += 1;
    }
    Ok(deleted)
}

pub(super) fn delete_legacy_managed_cloud_objects<S: CloudNotebookObjectStore>(
    store: &mut S,
    book_id: &str,
) -> Result<usize, String> {
    let prefix = format!("syllepsis-sync/books/{book_id}/");
    delete_every_object_under_prefix(store, &prefix)
}

/// Returns the store-relative prefix to delete. Refuses when the folder's `_book.md` names
/// another notebook, so two notebooks that map to one folder never lose each other's notes.
fn verify_human_readable_cloud_copy_is_ours<'root, S: CloudNotebookObjectStore>(
    store: &S,
    book_id: &str,
    human_readable_remote_root: &'root str,
) -> Result<&'root str, String> {
    let prefix = human_readable_remote_root.trim_start_matches('/');
    ensure_single_notebook_folder_under_cloud_root(prefix)?;
    let book_meta_path = format!("{prefix}{HUMAN_READABLE_BOOK_META_SUFFIX}");
    check_remote_book_identity(store.read_if_exists(&book_meta_path)?.as_deref(), book_id)?;
    Ok(prefix)
}

/// Guard against a malformed root widening the delete to `Syllepsis/` or the whole drive.
fn ensure_single_notebook_folder_under_cloud_root(prefix: &str) -> Result<(), String> {
    let folder = prefix
        .strip_prefix(HUMAN_READABLE_CLOUD_ROOT)
        .and_then(|rest| rest.strip_suffix('/'));
    match folder {
        Some(folder) if is_containable_segment(folder) => Ok(()),
        _ => Err(format!(
            "refusing to delete cloud folder {prefix:?}: not a single notebook folder under \
             {HUMAN_READABLE_CLOUD_ROOT}"
        )),
    }
}

/// Recursive on purpose: notes live in nested folders (`notes/{ulid}/patches/`, category dirs),
/// and cloud listings return only immediate children unless asked.
fn delete_every_object_under_prefix<S: CloudNotebookObjectStore>(
    store: &mut S,
    prefix: &str,
) -> Result<usize, String> {
    let entries = store
        .list(prefix, ManagedObjectListDepth::Recursive)
        .map_err(|error| format!("list cloud objects under {prefix}: {error}"))?;
    let mut deleted = 0_usize;
    for entry in &entries {
        store
            .delete(&entry.path)
            .map_err(|error| format!("delete cloud object {}: {error}", entry.path))?;
        deleted += 1;
    }
    // Only when something was there: an extra network round trip for an absent folder buys nothing.
    if deleted > 0 {
        store.remove_directory_tree(prefix)?;
    }
    Ok(deleted)
}
