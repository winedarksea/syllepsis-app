//! Deleting the current notebook and cleaning up its cloud copies (the human-readable
//! `/Syllepsis/{name}-{id tail}/` folder and the legacy `syllepsis-sync/books/{book_id}/` prefix).

use super::*;
use crate::book_lock::lock_book;
use syllepsis_core::sync::{is_containable_segment, ManagedObjectListDepth};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct DeleteBookCloudCleanupOutcome {
    pub provider: String,
    pub attempted: bool,
    pub connected: bool,
    pub deleted_object_count: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct DeleteCurrentBookReport {
    pub book_name: String,
    pub book_path: String,
    pub cloud_cleanup: Vec<DeleteBookCloudCleanupOutcome>,
}

/// Async, with the work on a blocking thread: it waits for cloud deletes and for the file
/// watcher's batch thread, and none of that may freeze the UI thread.
#[tauri::command]
pub async fn delete_current_book(
    app: AppHandle,
    expected_book_name: String,
) -> Result<DeleteCurrentBookReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        delete_current_book_blocking(&app, &state, expected_book_name)
    })
    .await
    .map_err(|error| format!("delete notebook task failed: {error}"))?
}

fn delete_current_book_blocking(
    app: &AppHandle,
    state: &AppState,
    expected_book_name: String,
) -> Result<DeleteCurrentBookReport, String> {
    // Held for the whole delete: an in-flight sync pass could otherwise re-upload the folder we
    // just removed from the cloud. Taken here, not in `delete_cloud_book_prefix`, because the
    // upload pass calls that while already holding the (non-re-entrant) lock.
    let _sync_guard = acquire_sync_lock_for_user_initiated_sync(state)?;
    let (book_name, book_path, book_id, book_root) = {
        let guard = lock_book(&state.book);
        let book = guard
            .as_ref()
            .ok_or_else(|| "no book is open".to_string())?;
        (
            book.metadata.name.clone(),
            book.root.display().to_string(),
            book.metadata.book_id.clone(),
            book.root.clone(),
        )
    };

    if expected_book_name != book_name {
        return Err("confirmation did not match the current notebook name".to_string());
    }

    let cloud_cleanup = delete_cloud_copies_for_providers_with_sync_state(
        state,
        &CloudBookIdentity {
            book_root: &book_root,
            book_name: &book_name,
            book_id: &book_id,
        },
    )?;

    // Waits for the watcher's batch thread, so no batch writes `_sync/activity.jsonl` (or
    // anything else) into the folder while it is being removed.
    crate::book_watcher::stop_and_wait(state);
    let removed = crate::commands::book::forget_tracked_book(app.clone(), book_path.clone())
        .and_then(|()| {
            fs::remove_dir_all(&book_root)
                .map_err(|error| format!("delete notebook folder from disk: {error}"))
        });
    if let Err(error) = removed {
        // The book stays open, so it must stay watched (and the search cache trusted again).
        crate::book_watcher::start_for_open_book_or_log(app);
        return Err(error);
    }
    *lock_book(&state.book) = None;
    state.invalidate_llm_service();
    // The deleted book's plaintext corpus must not outlive it in memory.
    state.invalidate_derived_caches(crate::state::CacheScope::All);

    Ok(DeleteCurrentBookReport {
        book_name,
        book_path,
        cloud_cleanup,
    })
}

fn delete_cloud_copies_for_providers_with_sync_state(
    state: &AppState,
    book: &CloudBookIdentity<'_>,
) -> Result<Vec<DeleteBookCloudCleanupOutcome>, String> {
    // Before anything is deleted: an unreadable provider marker must stop the delete, not leave a
    // cloud copy behind unreported.
    Ok(cloud_providers_with_sync_state_for_book(book.book_root)?
        .into_iter()
        .map(|provider| {
            let connected = match credentials_for(state, &provider) {
                Ok(_) => true,
                Err(CloudCredentialsError::NotConnected { .. }) => false,
                Err(error) => {
                    return DeleteBookCloudCleanupOutcome {
                        provider,
                        attempted: false,
                        connected: false,
                        deleted_object_count: 0,
                        error: Some(error.to_string()),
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
            // Each provider's copy may live in a different folder (saved per provider).
            let result = opendal_store_for(state, &provider).and_then(|mut store| {
                let human_readable_remote_root =
                    resolved_cloud_book_sync_root(book, &provider, &store)?;
                delete_notebook_cloud_copies(&mut store, book.book_id, &human_readable_remote_root)
            });
            match result {
                Ok(deleted_object_count) => DeleteBookCloudCleanupOutcome {
                    provider,
                    attempted: true,
                    connected: true,
                    deleted_object_count,
                    error: None,
                },
                Err(error) => {
                    recover_native_google_drive_token_after_failed_operation(state, &provider);
                    DeleteBookCloudCleanupOutcome {
                        provider,
                        attempted: true,
                        connected: true,
                        deleted_object_count: 0,
                        error: Some(error),
                    }
                }
            }
        })
        .collect())
}

/// Deletes both cloud layouts of one notebook. `human_readable_remote_root` is the
/// `resolved_cloud_book_sync_root` value (`/Syllepsis/{folder}/`); the store's root is `/`.
///
/// That folder is the saved or discovered one, but `_book.md` is
/// user-editable and earlier layouts named folders differently, so this notebook may also own
/// folders under other names. Those are found by identity (their `_book.md` names this
/// `book_id`), not by recomputing a name; otherwise they would survive the delete and
/// `list_cloud_books` would keep offering the deleted notebook.
pub(super) fn delete_notebook_cloud_copies<S: CloudNotebookObjectStore>(
    store: &mut S,
    book_id: &str,
    human_readable_remote_root: &str,
) -> Result<usize, String> {
    // Verify and discover before deleting anything, so a refusal leaves both layouts untouched.
    let mut human_readable_prefixes: BTreeSet<String> =
        verify_human_readable_cloud_copy_is_ours(store, book_id, human_readable_remote_root)?
            .map(str::to_string)
            .into_iter()
            .collect();
    // Every folder name, not only this notebook's `-{id tail}`: earlier layouts named folders
    // differently, and identity alone proves ownership.
    human_readable_prefixes.extend(cloud_folder_prefixes_owned_by_book(store, book_id, |_| {
        true
    })?);
    let mut deleted = delete_legacy_managed_cloud_objects(store, book_id)?;
    for prefix in &human_readable_prefixes {
        deleted += delete_every_object_under_prefix(store, prefix)?;
    }
    Ok(deleted)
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

/// Returns the store-relative prefix to delete, or `None` when the folder holds nothing (never
/// uploaded to this provider). Deleting needs proof the folder belongs to this notebook: a
/// `_book.md` naming this `book_id`. One naming another notebook, or a populated folder without
/// `_book.md` (the user may have pointed sync at a folder of their own), is refused.
fn verify_human_readable_cloud_copy_is_ours<'root, S: CloudNotebookObjectStore>(
    store: &S,
    book_id: &str,
    human_readable_remote_root: &'root str,
) -> Result<Option<&'root str>, String> {
    let prefix = human_readable_remote_root.trim_start_matches('/');
    ensure_single_notebook_folder_under_cloud_root(prefix)?;
    let book_meta_path = format!("{prefix}{HUMAN_READABLE_BOOK_META_SUFFIX}");
    match store.read_if_exists(&book_meta_path)? {
        Some(bytes) => {
            check_remote_book_identity(Some(&bytes), book_id)?;
            Ok(Some(prefix))
        }
        None => {
            let entries = store
                .list(prefix, ManagedObjectListDepth::Recursive)
                .map_err(|error| format!("list cloud objects under {prefix}: {error}"))?;
            if entries.is_empty() {
                return Ok(None);
            }
            Err(format!(
                "refusing to delete cloud folder {prefix:?}: it has no \
                 {HUMAN_READABLE_BOOK_META_SUFFIX} proving it belongs to this notebook \
                 ({} object(s) left untouched)",
                entries.len()
            ))
        }
    }
}

/// Guard against a malformed root widening the delete to `Syllepsis/` or the whole drive.
pub(super) fn ensure_single_notebook_folder_under_cloud_root(prefix: &str) -> Result<(), String> {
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
