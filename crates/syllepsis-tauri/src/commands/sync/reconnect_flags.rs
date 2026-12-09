//! needs_reconnect: which connected providers must go through OAuth again.
//!
//! Three signals, merged at status time:
//! - the persisted flag in the connection-markers file (survives restarts);
//! - this session's record, written by `credentials_for` when the provider rejects the grant.
//!   `credentials_for` has no `AppHandle` (it runs deep in sync passes), so it records in memory
//!   and the next status query persists it;
//! - a connected marker with no tokens in the vault, which is what a reset or unreadable vault
//!   (e.g. Android's store after a reinstall) looks like. Showing "Connected" there would leave
//!   every sync failing with no hint why. Providers authorized by the platform (Google Drive on
//!   Android) never have vault tokens, so they are exempt; their lost grant shows up as
//!   `ConsentRequired` in `credentials_for` instead.

use super::*;

pub(super) fn record_cloud_sync_provider_needs_reconnect(state: &AppState, provider: &str) {
    state
        .cloud_sync_providers_needing_reconnect
        .lock()
        .unwrap()
        .insert(provider.to_string());
}

pub(super) fn clear_recorded_cloud_sync_provider_needs_reconnect(state: &AppState, provider: &str) {
    state
        .cloud_sync_providers_needing_reconnect
        .lock()
        .unwrap()
        .remove(provider);
}

/// Connected providers and the subset of them that needs reconnecting.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct CloudSyncConnectionView {
    pub(super) connected: BTreeSet<String>,
    pub(super) needs_reconnect: BTreeSet<String>,
}

/// Merge the signals and persist the durable ones. A vault that cannot be read flags every
/// connected provider for this view only: a denied keychain prompt is not proof the grant is gone,
/// so it is not written down, but reconnecting is also what retries the vault.
pub(super) fn cloud_sync_connection_view_with_store(
    state: &AppState,
    store: &mut impl VaultStore,
    markers_path: &Path,
) -> Result<CloudSyncConnectionView, String> {
    cloud_sync_connection_view_with_store_and_native_providers(
        state,
        store,
        markers_path,
        provider_uses_native_authorization,
    )
}

/// [`cloud_sync_connection_view_with_store`] with the platform-authorized predicate injected.
pub(super) fn cloud_sync_connection_view_with_store_and_native_providers(
    state: &AppState,
    store: &mut impl VaultStore,
    markers_path: &Path,
    provider_uses_native_authorization: impl Fn(&str) -> bool,
) -> Result<CloudSyncConnectionView, String> {
    let markers = load_cloud_sync_connection_state_from_path(markers_path)?;
    let connected = markers.providers;
    if connected.is_empty() {
        // Skip the vault read so a device with nothing connected never sees a keychain prompt.
        return Ok(CloudSyncConnectionView::default());
    }
    let recorded_this_session = state
        .cloud_sync_providers_needing_reconnect
        .lock()
        .unwrap()
        .clone();
    let providers_expecting_vault_tokens: BTreeSet<String> = connected
        .iter()
        .filter(|provider| !provider_uses_native_authorization(provider))
        .cloned()
        .collect();
    let providers_missing_vault_tokens =
        connected_providers_missing_vault_tokens(state, store, &providers_expecting_vault_tokens);
    let mut durable_needs_reconnect: BTreeSet<String> = markers
        .needs_reconnect
        .union(&recorded_this_session)
        .cloned()
        .collect();
    let mut view_only_needs_reconnect = BTreeSet::new();
    match providers_missing_vault_tokens {
        Ok(missing) => durable_needs_reconnect.extend(missing),
        Err(error) => {
            tracing::warn!(%error, "vault unreadable; connected providers shown as needing reconnect");
            view_only_needs_reconnect = providers_expecting_vault_tokens;
        }
    }
    durable_needs_reconnect.retain(|provider| connected.contains(provider));
    add_cloud_sync_providers_needing_reconnect_at_path(markers_path, &durable_needs_reconnect)?;
    let needs_reconnect = durable_needs_reconnect
        .union(&view_only_needs_reconnect)
        .cloned()
        .collect();
    Ok(CloudSyncConnectionView {
        connected,
        needs_reconnect,
    })
}

pub(super) fn cloud_sync_connection_view(
    app: &AppHandle,
    state: &AppState,
) -> Result<CloudSyncConnectionView, String> {
    let mut store = KeyringVaultStore::new();
    cloud_sync_connection_view_with_store(
        state,
        &mut store,
        &cloud_sync_connection_markers_path(app)?,
    )
}

/// Persist this session's recorded flags without building a status (after a sync pass).
pub(super) fn persist_recorded_needs_reconnect_flags(app: &AppHandle, state: &AppState) {
    let recorded_this_session = state
        .cloud_sync_providers_needing_reconnect
        .lock()
        .unwrap()
        .clone();
    if recorded_this_session.is_empty() {
        return;
    }
    let result = cloud_sync_connection_markers_path(app).and_then(|path| {
        add_cloud_sync_providers_needing_reconnect_at_path(&path, &recorded_this_session)
    });
    if let Err(error) = result {
        tracing::warn!(%error, "could not persist needs_reconnect flags");
    }
}

fn connected_providers_missing_vault_tokens(
    state: &AppState,
    store: &mut impl VaultStore,
    connected: &BTreeSet<String>,
) -> Result<BTreeSet<String>, String> {
    let mut vault = state.secrets_vault_cache.lock().unwrap();
    let mut missing = BTreeSet::new();
    for provider in connected {
        let has_any_token = vault
            .read_sync_tokens(store, provider)?
            .is_some_and(|tokens| {
                [tokens.access_token, tokens.refresh_token]
                    .iter()
                    .flatten()
                    .any(|token| !token.trim().is_empty())
            });
        if !has_any_token {
            missing.insert(provider.clone());
        }
    }
    Ok(missing)
}
