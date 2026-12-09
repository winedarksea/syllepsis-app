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

/// The notice for a failed pass: shown exactly when the status would show the provider as needing
/// reconnect (`reconnect_flags`). That covers a grant `credentials_for` recorded as rejected, a
/// lost native consent, missing vault tokens, and an unreadable vault, which the view flags for
/// display only so a transient keychain failure is never written down. Any other failure is not
/// the user's to fix by reconnecting. The vault cache remembers a failed load, so this adds no
/// keychain prompt.
pub(super) fn reconnect_needed_notice_after_failed_pass_with_store(
    state: &AppState,
    store: &mut impl VaultStore,
    markers_path: &Path,
    provider: &str,
) -> Result<Option<CloudSyncReconnectNeeded>, String> {
    let descriptor = descriptor_for(provider)?;
    let view = cloud_sync_connection_view_with_store(state, store, markers_path)?;
    if !view.needs_reconnect.contains(provider) {
        return Ok(None);
    }
    Ok(Some(CloudSyncReconnectNeeded {
        provider: descriptor.provider,
        display_name: descriptor.display_name,
    }))
}

pub(super) fn notify_reconnect_needed_after_failed_pass(
    app: &AppHandle,
    state: &AppState,
    provider: &str,
) {
    let notice = cloud_sync_connection_markers_path(app).and_then(|markers_path| {
        reconnect_needed_notice_after_failed_pass_with_store(
            state,
            &mut KeyringVaultStore::new(),
            &markers_path,
            provider,
        )
    });
    let notice = match notice {
        Ok(Some(notice)) => notice,
        Ok(None) => return,
        Err(error) => {
            tracing::warn!(%error, "could not decide on a reconnect notice");
            return;
        }
    };
    if let Err(error) = app.emit(CLOUD_SYNC_RECONNECT_NEEDED_EVENT, notice) {
        tracing::warn!(%error, "failed to emit {CLOUD_SYNC_RECONNECT_NEEDED_EVENT}");
    }
}
