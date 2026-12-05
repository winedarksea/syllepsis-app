//! `cloud-provider.json` and `cloud-sync-connected-providers.json` state, managed-cloud state discovery.

use super::*;
use crate::book_lock::lock_book;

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

pub(super) fn active_cloud_provider_for_book_root(
    book_root: &Path,
) -> Result<Option<String>, String> {
    let path = active_cloud_provider_path(book_root);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let inferred = infer_single_known_cloud_provider_for_book_root(book_root);
            if let Some(provider) = inferred.as_deref() {
                save_active_cloud_provider_for_book_root(book_root, Some(provider))?;
            }
            return Ok(inferred);
        }
        Err(error) => {
            return Err(format!(
                "read active cloud provider from {}: {error}",
                path.display()
            ))
        }
    };
    let marker: ActiveCloudProviderMarker = serde_json::from_str(&text).map_err(|error| {
        format!(
            "parse active cloud provider from {}: {error}",
            path.display()
        )
    })?;
    Ok(marker.provider)
}

fn infer_single_known_cloud_provider_for_book_root(book_root: &Path) -> Option<String> {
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
    match providers.as_slice() {
        [provider] => Some(provider.clone()),
        _ => None,
    }
}

pub(super) fn save_active_cloud_provider_for_book_root(
    book_root: &Path,
    provider: Option<&str>,
) -> Result<(), String> {
    let path = active_cloud_provider_path(book_root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "create active cloud provider directory {}: {error}",
                parent.display()
            )
        })?;
    }
    let marker = ActiveCloudProviderMarker {
        provider: provider.map(str::to_string),
    };
    let text = serde_json::to_string_pretty(&marker)
        .map_err(|error| format!("serialize active cloud provider: {error}"))?;
    fs::write(&path, text)
        .map_err(|error| format!("write active cloud provider to {}: {error}", path.display()))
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
    let path = cloud_sync_connection_markers_path(app)?;
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(error) => {
            return Err(format!(
                "read cloud sync connection markers from {}: {error}",
                path.display()
            ))
        }
    };
    let markers: CloudSyncConnectionMarkers = serde_json::from_str(&text).map_err(|error| {
        format!(
            "parse cloud sync connection markers from {}: {error}",
            path.display()
        )
    })?;
    Ok(markers.providers)
}

fn save_cloud_sync_connection_markers(
    app: &AppHandle,
    providers: BTreeSet<String>,
) -> Result<(), String> {
    let path = cloud_sync_connection_markers_path(app)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "create cloud sync connection marker directory {}: {error}",
                parent.display()
            )
        })?;
    }
    let text = serde_json::to_string_pretty(&CloudSyncConnectionMarkers { providers })
        .map_err(|error| format!("serialize cloud sync connection markers: {error}"))?;
    fs::write(&path, text).map_err(|error| {
        format!(
            "write cloud sync connection markers to {}: {error}",
            path.display()
        )
    })
}

pub(super) fn mark_cloud_sync_provider_connected(
    app: &AppHandle,
    provider: &str,
    connected: bool,
) -> Result<(), String> {
    descriptor_for(provider)?;
    let mut providers = load_cloud_sync_connection_markers(app)?;
    if connected {
        providers.insert(provider.to_string());
    } else {
        providers.remove(provider);
    }
    save_cloud_sync_connection_markers(app, providers)
}

pub(super) fn managed_cloud_state_providers_for_book(book_root: &Path) -> Vec<String> {
    let mut providers = fs::read_dir(layout::sync_dir(book_root))
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter_map(|name| {
            if !name.starts_with(MANAGED_CLOUD_STATE_FILE_PREFIX)
                || !name.ends_with(MANAGED_CLOUD_STATE_FILE_SUFFIX)
            {
                return None;
            }
            let provider = name
                .trim_start_matches(MANAGED_CLOUD_STATE_FILE_PREFIX)
                .trim_end_matches(MANAGED_CLOUD_STATE_FILE_SUFFIX)
                .trim();
            if provider.is_empty() {
                None
            } else {
                Some(provider.to_string())
            }
        })
        .collect::<Vec<_>>();
    providers.sort();
    providers.dedup();
    providers
}
