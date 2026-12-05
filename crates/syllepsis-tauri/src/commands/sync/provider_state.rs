//! `cloud-provider.json` and `cloud-sync-connected-providers.json` state, managed-cloud state discovery.
//!
//! Both files are written atomically, and an unreadable one is treated as absent (with a warning):
//! these are convenience markers, and a truncated file must never block every cloud command.

use super::*;
use crate::book_lock::lock_book;
use syllepsis_core::storage::write_atomic;

#[derive(Default, Serialize, Deserialize)]
struct CloudSyncConnectionMarkers {
    providers: BTreeSet<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct ActiveCloudProviderMarker {
    provider: Option<String>,
}

fn active_cloud_provider_path(book_root: &Path) -> PathBuf {
    layout::sync_dir(book_root).join(ACTIVE_CLOUD_PROVIDER_FILE)
}

/// `Ok(None)` for a missing file and for one that cannot be read or parsed (logged), so the
/// caller's "absent" path rebuilds it. Only the caller knows what absent means for its file.
fn read_json_state_file_treating_bad_as_absent<T: serde::de::DeserializeOwned>(
    path: &Path,
    description: &str,
) -> Option<T> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => {
            tracing::warn!(
                path = %path.display(),
                error = %error,
                "unreadable {description}; treating it as absent"
            );
            return None;
        }
    };
    match serde_json::from_str(&text) {
        Ok(value) => Some(value),
        Err(error) => {
            tracing::warn!(
                path = %path.display(),
                error = %error,
                "unparseable {description}; treating it as absent"
            );
            None
        }
    }
}

fn write_json_state_file_atomically<T: Serialize>(
    path: &Path,
    value: &T,
    description: &str,
) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|error| format!("serialize {description}: {error}"))?;
    write_atomic(path, text.as_bytes())
        .map_err(|error| format!("write {description} to {}: {error}", path.display()))
}

pub(super) fn active_cloud_provider_for_book_root(
    book_root: &Path,
) -> Result<Option<String>, String> {
    let path = active_cloud_provider_path(book_root);
    if let Some(marker) = read_json_state_file_treating_bad_as_absent::<ActiveCloudProviderMarker>(
        &path,
        "active cloud provider marker",
    ) {
        return Ok(marker.provider);
    }
    let inferred = infer_single_known_cloud_provider_for_book_root(book_root);
    // Persist only a real inference: writing `None` would stop a later first sync (which creates
    // a state file) from ever being inferred.
    if let Some(provider) = inferred.as_deref() {
        save_active_cloud_provider_for_book_root(book_root, Some(provider))?;
    }
    Ok(inferred)
}

/// Provider ids named by `_sync/state-{provider}.json` (human-readable sync) or
/// `_sync/managed-cloud-{provider}.json` (legacy), limited to known providers.
fn providers_named_by_sync_state_files(book_root: &Path) -> Vec<String> {
    let mut providers = fs::read_dir(layout::sync_dir(book_root))
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter_map(|name| {
            name.strip_prefix("state-")
                .and_then(|value| value.strip_suffix(".json"))
                .or_else(|| {
                    name.strip_prefix(MANAGED_CLOUD_STATE_FILE_PREFIX)
                        .and_then(|value| value.strip_suffix(MANAGED_CLOUD_STATE_FILE_SUFFIX))
                })
                .map(str::to_string)
        })
        .filter(|provider| descriptor_for(provider).is_ok())
        .collect::<Vec<_>>();
    providers.sort();
    providers.dedup();
    providers
}

fn infer_single_known_cloud_provider_for_book_root(book_root: &Path) -> Option<String> {
    match providers_named_by_sync_state_files(book_root).as_slice() {
        [provider] => Some(provider.clone()),
        _ => None,
    }
}

/// Every provider this notebook may have a cloud copy on: sync-state files of either layout plus
/// the active-provider marker (read without inference, so this never writes).
pub(super) fn cloud_providers_with_sync_state_for_book(book_root: &Path) -> Vec<String> {
    let mut providers = providers_named_by_sync_state_files(book_root);
    let active_marker = read_json_state_file_treating_bad_as_absent::<ActiveCloudProviderMarker>(
        &active_cloud_provider_path(book_root),
        "active cloud provider marker",
    );
    if let Some(provider) = active_marker.and_then(|marker| marker.provider) {
        if descriptor_for(&provider).is_ok() {
            providers.push(provider);
        }
    }
    providers.sort();
    providers.dedup();
    providers
}

pub(super) fn save_active_cloud_provider_for_book_root(
    book_root: &Path,
    provider: Option<&str>,
) -> Result<(), String> {
    let marker = ActiveCloudProviderMarker {
        provider: provider.map(str::to_string),
    };
    write_json_state_file_atomically(
        &active_cloud_provider_path(book_root),
        &marker,
        "active cloud provider",
    )
}

pub(super) fn active_cloud_provider_for_current_book(
    state: &AppState,
) -> Result<Option<String>, String> {
    let guard = lock_book(&state.book);
    let Some(book) = guard.as_ref() else {
        return Ok(None);
    };
    active_cloud_provider_for_book_root(&book.root)
}

pub(super) fn set_active_cloud_provider_for_current_book(
    state: &AppState,
    provider: &str,
) -> Result<(), String> {
    descriptor_for(provider)?;
    let guard = lock_book(&state.book);
    let book = guard
        .as_ref()
        .ok_or_else(|| "no book is open".to_string())?;
    save_active_cloud_provider_for_book_root(&book.root, Some(provider))
}

pub(super) fn clear_active_cloud_provider_if_matches_current_book(
    state: &AppState,
    provider: &str,
) -> Result<(), String> {
    let guard = lock_book(&state.book);
    let Some(book) = guard.as_ref() else {
        return Ok(());
    };
    if active_cloud_provider_for_book_root(&book.root)?.as_deref() == Some(provider) {
        save_active_cloud_provider_for_book_root(&book.root, None)?;
    }
    Ok(())
}

fn cloud_sync_connection_markers_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|dir| dir.join(CLOUD_SYNC_CONNECTION_MARKERS_FILE))
        .map_err(|error| format!("resolve cloud sync connection marker path: {error}"))
}

pub(super) fn load_cloud_sync_connection_markers(
    app: &AppHandle,
) -> Result<BTreeSet<String>, String> {
    Ok(load_cloud_sync_connection_markers_from_path(
        &cloud_sync_connection_markers_path(app)?,
    ))
}

/// A bad file reads as "no providers connected": the user reconnects, which rewrites it.
pub(super) fn load_cloud_sync_connection_markers_from_path(path: &Path) -> BTreeSet<String> {
    read_json_state_file_treating_bad_as_absent::<CloudSyncConnectionMarkers>(
        path,
        "cloud sync connection markers",
    )
    .map(|markers| markers.providers)
    .unwrap_or_default()
}

pub(super) fn save_cloud_sync_connection_markers_to_path(
    path: &Path,
    providers: BTreeSet<String>,
) -> Result<(), String> {
    write_json_state_file_atomically(
        path,
        &CloudSyncConnectionMarkers { providers },
        "cloud sync connection markers",
    )
}

pub(super) fn mark_cloud_sync_provider_connected(
    app: &AppHandle,
    provider: &str,
    connected: bool,
) -> Result<(), String> {
    descriptor_for(provider)?;
    let path = cloud_sync_connection_markers_path(app)?;
    let mut providers = load_cloud_sync_connection_markers_from_path(&path);
    if connected {
        providers.insert(provider.to_string());
    } else {
        providers.remove(provider);
    }
    save_cloud_sync_connection_markers_to_path(&path, providers)
}
