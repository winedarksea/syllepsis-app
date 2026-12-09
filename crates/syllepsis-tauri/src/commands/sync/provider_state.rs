//! `cloud-provider.json` and `cloud-sync-connected-providers.json` state, managed-cloud state discovery.
//!
//! `cloud-provider.json` is owned by `syllepsis_core::sync::CloudProviderMarker` (it also holds
//! each provider's saved remote root). Both files are written atomically. One with bad *content* (truncated, not JSON) is treated as
//! absent with a warning: these are convenience markers, and a damaged file must never block every
//! cloud command. One that cannot be *read* (permissions, a sharing violation, a directory in its
//! place) is an error instead: its content may be intact, and rebuilding it from "absent" would
//! overwrite it, e.g. dropping every other connected provider when one reconnects.

use super::*;
use crate::book_lock::lock_book;
use syllepsis_core::storage::write_atomic;
use syllepsis_core::sync::{load_cloud_provider_marker, update_cloud_provider_marker};

#[derive(Default, Serialize, Deserialize)]
pub(super) struct CloudSyncConnectionMarkers {
    pub(super) providers: BTreeSet<String>,
    /// Connected providers whose grant was rejected (`invalid_grant`) or whose vault tokens went
    /// missing. Persisted because a dead grant is only discovered by a network call, and the UI
    /// must keep saying "reconnect" across restarts until the user does.
    #[serde(default)]
    pub(super) needs_reconnect: BTreeSet<String>,
}

/// The active provider named by `cloud-provider.json`: `Ok(None)` when the file is missing or
/// unparseable, `Ok(Some(None))` when it names no provider.
fn read_active_cloud_provider_marker(book_root: &Path) -> Result<Option<Option<String>>, String> {
    load_cloud_provider_marker(book_root)
        .map(|marker| marker.map(|marker| marker.provider))
        .map_err(|error| format!("read active cloud provider marker: {error}"))
}

/// `Ok(None)` for a missing file and for one whose content does not parse (logged), so the
/// caller's "absent" path rebuilds it. Only the caller knows what absent means for its file. Any
/// other read failure is `Err`: the file may be intact, so nothing may overwrite it.
fn read_json_state_file_treating_bad_content_as_absent<T: serde::de::DeserializeOwned>(
    path: &Path,
    description: &str,
) -> Result<Option<T>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("read {description} at {}: {error}", path.display())),
    };
    match serde_json::from_str(&text) {
        Ok(value) => Ok(Some(value)),
        Err(error) => {
            tracing::warn!(
                file = %syllepsis_core::log_redaction::loggable_file_name(path),
                error = %error,
                "unparseable {description}; treating it as absent"
            );
            Ok(None)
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
    if let Some(provider) = read_active_cloud_provider_marker(book_root)? {
        return Ok(provider);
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
/// the active-provider marker (read without inference, so this never writes). An unreadable marker
/// is an error: guessing without it could skip a provider that still holds a copy.
pub(super) fn cloud_providers_with_sync_state_for_book(
    book_root: &Path,
) -> Result<Vec<String>, String> {
    let mut providers = providers_named_by_sync_state_files(book_root);
    if let Some(provider) = read_active_cloud_provider_marker(book_root)?.flatten() {
        if descriptor_for(&provider).is_ok() {
            providers.push(provider);
        }
    }
    providers.sort();
    providers.dedup();
    Ok(providers)
}

pub(super) fn save_active_cloud_provider_for_book_root(
    book_root: &Path,
    provider: Option<&str>,
) -> Result<(), String> {
    // Read-modify-write: the saved remote roots in the same file must survive.
    update_cloud_provider_marker(book_root, |marker| {
        marker.provider = provider.map(str::to_string);
    })
    .map_err(|error| format!("write active cloud provider: {error}"))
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

pub(super) fn cloud_sync_connection_markers_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|dir| dir.join(CLOUD_SYNC_CONNECTION_MARKERS_FILE))
        .map_err(|error| format!("resolve cloud sync connection marker path: {error}"))
}

pub(super) fn load_cloud_sync_connection_markers(
    app: &AppHandle,
) -> Result<BTreeSet<String>, String> {
    load_cloud_sync_connection_markers_from_path(&cloud_sync_connection_markers_path(app)?)
}

/// A file with bad content reads as "no providers connected": the user reconnects, which rewrites
/// it. An unreadable file is an error (see the module docs).
pub(super) fn load_cloud_sync_connection_state_from_path(
    path: &Path,
) -> Result<CloudSyncConnectionMarkers, String> {
    Ok(
        read_json_state_file_treating_bad_content_as_absent::<CloudSyncConnectionMarkers>(
            path,
            "cloud sync connection markers",
        )?
        .unwrap_or_default(),
    )
}

pub(super) fn load_cloud_sync_connection_markers_from_path(
    path: &Path,
) -> Result<BTreeSet<String>, String> {
    Ok(load_cloud_sync_connection_state_from_path(path)?.providers)
}

pub(super) fn save_cloud_sync_connection_state_to_path(
    path: &Path,
    markers: &CloudSyncConnectionMarkers,
) -> Result<(), String> {
    write_json_state_file_atomically(path, markers, "cloud sync connection markers")
}

pub(super) fn mark_cloud_sync_provider_connected(
    app: &AppHandle,
    provider: &str,
    connected: bool,
) -> Result<(), String> {
    descriptor_for(provider)?;
    mark_cloud_sync_provider_connected_at_path(
        &cloud_sync_connection_markers_path(app)?,
        provider,
        connected,
    )?;
    // Either way the old reconnect verdict is void: a working connect (or sync pass) proved the
    // grant, and a disconnect leaves nothing to reconnect.
    clear_recorded_cloud_sync_provider_needs_reconnect(&app.state::<AppState>(), provider);
    Ok(())
}

/// Read-modify-write of the markers file; a read failure aborts before anything is written.
/// Both directions clear the provider's needs_reconnect flag (see the caller above).
pub(super) fn mark_cloud_sync_provider_connected_at_path(
    path: &Path,
    provider: &str,
    connected: bool,
) -> Result<(), String> {
    let mut markers = load_cloud_sync_connection_state_from_path(path)?;
    if connected {
        markers.providers.insert(provider.to_string());
    } else {
        markers.providers.remove(provider);
    }
    markers.needs_reconnect.remove(provider);
    save_cloud_sync_connection_state_to_path(path, &markers)
}

/// Persist needs_reconnect for those of `providers` that are marked connected. Writes only on a
/// change, since this runs on every status query.
pub(super) fn add_cloud_sync_providers_needing_reconnect_at_path(
    path: &Path,
    providers: &BTreeSet<String>,
) -> Result<(), String> {
    let mut markers = load_cloud_sync_connection_state_from_path(path)?;
    let newly_flagged: Vec<String> = providers
        .iter()
        .filter(|provider| markers.providers.contains(*provider))
        .filter(|provider| !markers.needs_reconnect.contains(*provider))
        .cloned()
        .collect();
    if newly_flagged.is_empty() {
        return Ok(());
    }
    markers.needs_reconnect.extend(newly_flagged);
    save_cloud_sync_connection_state_to_path(path, &markers)
}
