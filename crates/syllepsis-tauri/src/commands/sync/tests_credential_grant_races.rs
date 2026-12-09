//! A refresh runs without the vault lock, so a disconnect or reconnect can land mid-refresh. The
//! refresh must then not put its stale grant back into the process cache (or the vault).

use super::*;
use crate::secrets::test_support::MemoryVaultStore;
use crate::secrets::CachedSecretsVault;

const OLD_REFRESH_TOKEN: &str = "old-refresh";
const NEW_REFRESH_TOKEN: &str = "new-refresh";

fn seed_expired_google_grant(store: &mut MemoryVaultStore) {
    CachedSecretsVault::default()
        .write_sync_tokens(
            store,
            "google_drive",
            SyncTokens {
                access_token: Some("expired-access".to_string()),
                refresh_token: Some(OLD_REFRESH_TOKEN.to_string()),
                access_token_expires_at_unix_seconds: Some(1),
            },
        )
        .unwrap();
}

fn refreshed_access_token() -> CloudAccessToken {
    CloudAccessToken {
        token: "access-from-old-grant".to_string(),
        expires_at: Some(SystemTime::now() + Duration::from_secs(60 * 60)),
        rotated_refresh_token: None,
    }
}

/// The state's vault cache is loaded by the time the refresh runs, so writes through it with a
/// throwaway store change what the guard reads, as a concurrent connect or disconnect would.
fn throwaway_store() -> MemoryVaultStore {
    MemoryVaultStore::default()
}

#[test]
fn refresh_overlapping_a_reconnect_does_not_re_cache_the_old_grant() {
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    seed_expired_google_grant(&mut store);
    let reconnected = cloud_credentials_for_tokens(
        "google_drive",
        Some("access-from-new-grant".to_string()),
        Some(SystemTime::now() + Duration::from_secs(60 * 60)),
        Some(NEW_REFRESH_TOKEN.to_string()),
    )
    .unwrap();
    let mut refresh_then_reconnect = |_: &str, _: Option<&str>, _: &str| {
        // What the connect flow does: vault write, then cache.
        state
            .secrets_vault_cache
            .lock()
            .unwrap()
            .write_sync_tokens(
                &mut throwaway_store(),
                "google_drive",
                sync_tokens_for_credentials(&reconnected),
            )
            .unwrap();
        cache_sync_credentials(&state, "google_drive", &reconnected);
        Ok(refreshed_access_token())
    };

    credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "google_drive",
        &mut refresh_then_reconnect,
    )
    .unwrap();

    let cached = cached_sync_credentials(&state, "google_drive").unwrap();
    assert_eq!(cached.refresh_token.as_deref(), Some(NEW_REFRESH_TOKEN));
    assert_eq!(
        cached.access_token.as_deref(),
        Some("access-from-new-grant")
    );
}

#[test]
fn refresh_overlapping_a_disconnect_leaves_nothing_cached() {
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    seed_expired_google_grant(&mut store);
    let mut refresh_then_disconnect = |_: &str, _: Option<&str>, _: &str| {
        state
            .secrets_vault_cache
            .lock()
            .unwrap()
            .delete_sync_tokens(&mut throwaway_store(), "google_drive")
            .unwrap();
        remove_cached_sync_credentials(&state, "google_drive");
        Ok(refreshed_access_token())
    };

    credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "google_drive",
        &mut refresh_then_disconnect,
    )
    .unwrap();

    // A cache hit would read as "connected" to delete and keep sync using the revoked grant.
    assert!(cached_sync_credentials(&state, "google_drive").is_none());
}
