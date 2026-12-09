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
    /// This device has a connection record for the provider.
    pub connected: bool,
    /// Connected, but sync cannot work until the user connects again: the provider rejected the
    /// grant, or the stored tokens are gone (reset vault). The UI should offer "Reconnect" rather
    /// than show the provider as connected.
    pub needs_reconnect: bool,
    pub requires_loro: bool,
    pub active_for_current_book: bool,
}

/// Disconnect outcome. Local tokens are always deleted; the revoke at the provider is best effort.
/// `revoked` true: the provider confirmed. `revoke_error` set: the user should remove access by
/// hand (the message names where). Both unset: there was no token on this device to revoke.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CloudSyncDisconnectResult {
    pub status: CloudSyncProviderStatus,
    pub revoked: bool,
    pub revoke_error: Option<String>,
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
    let connection_view = cloud_sync_connection_view(app, state)?;
    let active_provider = active_cloud_provider_for_current_book(state)?;
    Ok(cloud_descriptors()
        .into_iter()
        .map(|descriptor| CloudSyncProviderStatus {
            connected: connection_view.connected.contains(&descriptor.provider),
            needs_reconnect: connection_view
                .needs_reconnect
                .contains(&descriptor.provider),
            active_for_current_book: active_provider.as_deref() == Some(&descriptor.provider),
            requires_loro: true,
            provider: descriptor.provider,
            display_name: descriptor.display_name,
        })
        .collect())
}

/// Runs on a worker: the revoke is a network call, and a blocked IPC thread freezes the WebView.
#[tauri::command]
pub async fn disconnect_cloud_sync_provider(
    app_handle: AppHandle,
    provider: String,
) -> Result<CloudSyncDisconnectResult, String> {
    run_on_worker(app_handle, move |app, state| {
        let mut store = KeyringVaultStore::new();
        disconnect_cloud_sync_provider_with(
            state,
            &mut store,
            &cloud_sync_connection_markers_path(app)?,
            &provider,
            &mut revoke_provider_grant,
        )
    })
    .await
}

/// Delete everything local first, then revoke with the tokens captured beforehand, so a slow or
/// failing revoke can never leave tokens behind on the device.
pub(super) fn disconnect_cloud_sync_provider_with(
    state: &AppState,
    store: &mut impl VaultStore,
    markers_path: &Path,
    provider: &str,
    revoke_grant: &mut impl FnMut(&str, &RevocableTokens) -> Result<(), String>,
) -> Result<CloudSyncDisconnectResult, String> {
    let descriptor = descriptor_for(provider)?;
    let (tokens_to_revoke, token_read_error) = revocable_tokens_for(state, store, provider);
    {
        let mut vault = state.secrets_vault_cache.lock().unwrap();
        vault.delete_sync_tokens(store, provider)?;
    }
    state.pending_oauth.lock().unwrap().remove(provider);
    remove_cached_sync_credentials(state, provider);
    mark_cloud_sync_provider_connected_at_path(markers_path, provider, false)?;
    clear_recorded_cloud_sync_provider_needs_reconnect(state, provider);
    clear_active_cloud_provider_if_matches_current_book(state, provider)?;

    let revoke_outcome = if !tokens_to_revoke.is_empty() {
        Some(revoke_grant(provider, &tokens_to_revoke))
    } else {
        // Unreadable vault: there may be a live grant we could not see, so the user must check.
        token_read_error.map(Err)
    };
    if let Some(Err(error)) = &revoke_outcome {
        tracing::warn!(%provider, %error, "revoke on disconnect failed");
    }
    Ok(CloudSyncDisconnectResult {
        status: CloudSyncProviderStatus {
            provider: descriptor.provider,
            display_name: descriptor.display_name,
            connected: false,
            needs_reconnect: false,
            requires_loro: true,
            active_for_current_book: false,
        },
        revoked: matches!(revoke_outcome, Some(Ok(()))),
        revoke_error: match revoke_outcome {
            Some(Err(error)) => Some(revoke_failure_message(provider, &error)),
            _ => None,
        },
    })
}

/// The freshest tokens to revoke: the process cache (it holds a refreshed access token), else the
/// vault. A vault read error is returned beside the (empty) tokens so the disconnect can report it.
fn revocable_tokens_for(
    state: &AppState,
    store: &mut impl VaultStore,
    provider: &str,
) -> (RevocableTokens, Option<String>) {
    if let Some(credentials) = cached_sync_credentials(state, provider) {
        let tokens = RevocableTokens {
            access_token: credentials.access_token,
            refresh_token: credentials.refresh_token,
        };
        return (tokens, None);
    }
    let mut vault = state.secrets_vault_cache.lock().unwrap();
    match vault.read_sync_tokens(store, provider) {
        Ok(stored) => {
            let stored = stored.unwrap_or_default();
            let tokens = RevocableTokens {
                access_token: stored.access_token.filter(|token| !token.trim().is_empty()),
                refresh_token: stored
                    .refresh_token
                    .filter(|token| !token.trim().is_empty()),
            };
            (tokens, None)
        }
        Err(error) => (RevocableTokens::default(), Some(error)),
    }
}

#[tauri::command]
pub fn activate_cloud_sync_provider(
    app: AppHandle,
    state: State<AppState>,
    provider: String,
) -> Result<CloudSyncProviderStatus, String> {
    let descriptor = descriptor_for(&provider)?;
    let markers =
        load_cloud_sync_connection_state_from_path(&cloud_sync_connection_markers_path(&app)?)?;
    if !markers.providers.contains(&provider) {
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
        needs_reconnect: markers.needs_reconnect.contains(&provider),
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
