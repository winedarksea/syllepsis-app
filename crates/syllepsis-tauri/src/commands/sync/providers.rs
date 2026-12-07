//! Cloud provider descriptors, connection statuses, disconnect, and activation commands.

use super::*;
use crate::book_lock::run_on_worker;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CloudSyncProviderDescriptor {
    pub provider: String,
    pub display_name: String,
    pub auth_url_base: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CloudSyncProviderStatus {
    pub provider: String,
    pub display_name: String,
    pub connected: bool,
    pub requires_loro: bool,
    pub active_for_current_book: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CloudSyncConnectStart {
    pub provider: String,
    pub auth_url: String,
    pub redirect_uri: String,
    pub state: String,
}

#[tauri::command]
pub fn cloud_sync_provider_descriptors() -> Vec<CloudSyncProviderDescriptor> {
    cloud_descriptors()
}

#[tauri::command]
pub async fn cloud_sync_provider_statuses(
    app_handle: AppHandle,
) -> Result<Vec<CloudSyncProviderStatus>, String> {
    run_on_worker(app_handle, |app, state| {
        cloud_sync_provider_statuses_now(app, state)
    })
    .await
}

fn cloud_sync_provider_statuses_now(
    app: &AppHandle,
    state: &AppState,
) -> Result<Vec<CloudSyncProviderStatus>, String> {
    let connected_provider_ids = load_cloud_sync_connection_markers(app)?;
    let active_provider = active_cloud_provider_for_current_book(state)?;
    cloud_descriptors()
        .into_iter()
        .map(|descriptor| {
            Ok(CloudSyncProviderStatus {
                connected: connected_provider_ids.contains(&descriptor.provider),
                active_for_current_book: active_provider.as_deref() == Some(&descriptor.provider),
                requires_loro: true,
                provider: descriptor.provider,
                display_name: descriptor.display_name,
            })
        })
        .collect()
}

#[tauri::command]
pub fn disconnect_cloud_sync_provider(
    state: State<AppState>,
    app: AppHandle,
    provider: String,
) -> Result<CloudSyncProviderStatus, String> {
    let descriptor = descriptor_for(&provider)?;
    {
        let mut store = KeyringVaultStore::new();
        let mut vault = state.secrets_vault_cache.lock().unwrap();
        vault.delete_sync_tokens(&mut store, &provider)?;
    }
    state.pending_oauth.lock().unwrap().remove(&provider);
    remove_cached_sync_credentials(&state, &provider);
    mark_cloud_sync_provider_connected(&app, &provider, false)?;
    clear_active_cloud_provider_if_matches_current_book(&state, &provider)?;
    Ok(CloudSyncProviderStatus {
        provider: descriptor.provider,
        display_name: descriptor.display_name,
        connected: false,
        requires_loro: true,
        active_for_current_book: false,
    })
}

#[tauri::command]
pub fn activate_cloud_sync_provider(
    app: AppHandle,
    state: State<AppState>,
    provider: String,
) -> Result<CloudSyncProviderStatus, String> {
    let descriptor = descriptor_for(&provider)?;
    let connected_provider_ids = load_cloud_sync_connection_markers(&app)?;
    if !connected_provider_ids.contains(&provider) {
        return Err(format!(
            "{} is not connected on this device",
            descriptor.display_name
        ));
    }
    set_active_cloud_provider_for_current_book(&state, &provider)?;
    Ok(CloudSyncProviderStatus {
        provider: descriptor.provider,
        display_name: descriptor.display_name,
        connected: true,
        requires_loro: true,
        active_for_current_book: true,
    })
}

pub(super) fn cloud_descriptors() -> Vec<CloudSyncProviderDescriptor> {
    vec![
        CloudSyncProviderDescriptor {
            provider: "google_drive".to_string(),
            display_name: "Google Drive".to_string(),
            auth_url_base: "https://accounts.google.com/o/oauth2/v2/auth".to_string(),
        },
        CloudSyncProviderDescriptor {
            provider: "dropbox".to_string(),
            display_name: "Dropbox".to_string(),
            auth_url_base: "https://www.dropbox.com/oauth2/authorize".to_string(),
        },
        CloudSyncProviderDescriptor {
            provider: "onedrive".to_string(),
            display_name: "OneDrive".to_string(),
            auth_url_base: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize"
                .to_string(),
        },
    ]
}

pub(super) fn descriptor_for(provider: &str) -> Result<CloudSyncProviderDescriptor, String> {
    cloud_descriptors()
        .into_iter()
        .find(|descriptor| descriptor.provider == provider)
        .ok_or_else(|| format!("unknown cloud sync provider: {provider}"))
}
