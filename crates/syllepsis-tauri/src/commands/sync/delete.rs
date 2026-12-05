//! Deleting the current notebook and cleaning up its managed cloud data.

use super::*;
use crate::book_lock::lock_book;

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

    let cloud_cleanup =
        delete_managed_cloud_data_for_connected_providers(&state, &book_root, &book_id);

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

fn delete_managed_cloud_data_for_connected_providers(
    state: &AppState,
    book_root: &Path,
    book_id: &str,
) -> Vec<DeleteBookCloudCleanupOutcome> {
    let providers = managed_cloud_state_providers_for_book(book_root);
    providers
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
            match delete_cloud_book_prefix(state, &provider, book_id) {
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

pub(super) fn delete_cloud_book_prefix(
    state: &AppState,
    provider: &str,
    book_id: &str,
) -> Result<usize, String> {
    let mut store = opendal_store_for(state, provider)?;
    let prefix = format!("syllepsis-sync/books/{book_id}/");
    let entries = store.list(&prefix).map_err(|error| error.to_string())?;
    let mut deleted = 0_usize;
    for entry in entries {
        store
            .delete(&entry.path)
            .map_err(|error| format!("delete managed cloud object {}: {error}", entry.path))?;
        deleted += 1;
    }
    Ok(deleted)
}
