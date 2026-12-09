//! Tells the UI when a background sync pass found the provider's grant gone, so the user learns
//! sync has stopped without opening Settings. The frontend shows it once per provider until a
//! reconnect, so emitting on every failing pass (one per auto-sync interval) is fine.

use super::*;

pub const CLOUD_SYNC_RECONNECT_NEEDED_EVENT: &str = "cloud-sync-reconnect-needed";

/// Payload of [`CLOUD_SYNC_RECONNECT_NEEDED_EVENT`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CloudSyncReconnectNeeded {
    pub provider: String,
    pub display_name: String,
}

/// The notice for a failed pass, when that pass (or an earlier one this session) recorded the
/// provider as needing reconnect: `credentials_for` records it on `AuthExpired`, a missing token
/// or a lost native consent. Any other failure is not the user's to fix by reconnecting.
pub(super) fn reconnect_needed_notice_after_failed_pass(
    state: &AppState,
    provider: &str,
) -> Option<CloudSyncReconnectNeeded> {
    let recorded = state
        .cloud_sync_providers_needing_reconnect
        .lock()
        .unwrap()
        .contains(provider);
    if !recorded {
        return None;
    }
    let display_name = descriptor_for(provider)
        .map(|descriptor| descriptor.display_name)
        .unwrap_or_else(|_| provider.to_string());
    Some(CloudSyncReconnectNeeded {
        provider: provider.to_string(),
        display_name,
    })
}

pub(super) fn notify_reconnect_needed_after_failed_pass(
    app: &AppHandle,
    state: &AppState,
    provider: &str,
) {
    let Some(notice) = reconnect_needed_notice_after_failed_pass(state, provider) else {
        return;
    };
    if let Err(error) = app.emit(CLOUD_SYNC_RECONNECT_NEEDED_EVENT, notice) {
        tracing::warn!(%error, "failed to emit {CLOUD_SYNC_RECONNECT_NEEDED_EVENT}");
    }
}
