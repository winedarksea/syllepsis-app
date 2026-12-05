use super::*;
use crate::secrets::test_support::MemoryVaultStore;
use crate::secrets::CachedSecretsVault;
use std::cell::Cell;

/// Seed the store the way a completed connect flow would, through a throwaway cache so the
/// state-owned cache under test still starts cold.
fn seed_dropbox_tokens(store: &mut MemoryVaultStore) {
    CachedSecretsVault::default()
        .write_sync_tokens(
            store,
            "dropbox",
            SyncTokens {
                access_token: Some("access-token".to_string()),
                refresh_token: Some("refresh-token".to_string()),
            },
        )
        .unwrap();
}

#[test]
fn sync_credentials_cache_prevents_repeated_store_reads() {
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    seed_dropbox_tokens(&mut store);
    let reads_before = store.vault_get_count();
    let mut refresh_access_token = |_: &str, _: Option<&str>, _: &str| {
        panic!("dropbox should not refresh Google access tokens")
    };

    let first = credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "dropbox",
        &mut refresh_access_token,
    )
    .unwrap();
    assert_eq!(first.access_token.as_deref(), Some("access-token"));
    assert_eq!(first.refresh_token.as_deref(), Some("refresh-token"));
    // The cold read touches the single vault item exactly once.
    assert_eq!(store.vault_get_count() - reads_before, 1);

    let second = credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "dropbox",
        &mut refresh_access_token,
    )
    .unwrap();
    assert_eq!(second.access_token.as_deref(), Some("access-token"));
    // The in-memory cache serves the second read without re-touching the vault.
    assert_eq!(store.vault_get_count() - reads_before, 1);
}

#[test]
fn vault_cache_survives_credential_cache_eviction_without_extra_store_reads() {
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    seed_dropbox_tokens(&mut store);
    let reads_before = store.vault_get_count();
    let mut refresh_access_token = |_: &str, _: Option<&str>, _: &str| {
        panic!("dropbox should not refresh Google access tokens")
    };

    for _ in 0..3 {
        // Drop the per-provider credential cache each round: it is the *vault* cache that has to
        // keep the OS keychain (and its prompt) out of the loop.
        remove_cached_sync_credentials(&state, "dropbox");
        let credentials = credentials_for_with_store_and_refresh(
            &state,
            &mut store,
            "dropbox",
            &mut refresh_access_token,
        )
        .unwrap();
        assert_eq!(credentials.access_token.as_deref(), Some("access-token"));
    }

    assert_eq!(store.vault_get_count() - reads_before, 1);
}

#[test]
fn disconnect_updates_the_cached_vault_without_re_reading_the_store() {
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    seed_dropbox_tokens(&mut store);
    let mut refresh_access_token = |_: &str, _: Option<&str>, _: &str| {
        panic!("dropbox should not refresh Google access tokens")
    };
    credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "dropbox",
        &mut refresh_access_token,
    )
    .unwrap();

    {
        let mut vault = state.secrets_vault_cache.lock().unwrap();
        vault.delete_sync_tokens(&mut store, "dropbox").unwrap();
    }
    remove_cached_sync_credentials(&state, "dropbox");
    let reads_after_disconnect = store.vault_get_count();
    let error = credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "dropbox",
        &mut refresh_access_token,
    )
    .unwrap_err();

    assert!(error.contains("not connected"), "unexpected error: {error}");
    assert_eq!(store.vault_get_count(), reads_after_disconnect);
}

#[test]
fn cached_sync_credentials_can_be_cleared_for_disconnect() {
    let state = AppState::new();
    let credentials = cloud_credentials_for_tokens(
        "dropbox",
        Some("access-token".to_string()),
        None,
        Some("refresh-token".to_string()),
    )
    .unwrap();

    cache_sync_credentials(&state, "dropbox", &credentials);
    assert!(cached_sync_credentials(&state, "dropbox").is_some());

    remove_cached_sync_credentials(&state, "dropbox");
    assert!(cached_sync_credentials(&state, "dropbox").is_none());
}

#[test]
fn google_access_token_refresh_respects_expiry_window() {
    let state = AppState::new();
    let valid_credentials = cloud_credentials_for_tokens(
        "google_drive",
        Some("cached-access".to_string()),
        Some(SystemTime::now() + Duration::from_secs(60 * 60)),
        Some("refresh-token".to_string()),
    )
    .unwrap();
    cache_sync_credentials(&state, "google_drive", &valid_credentials);
    let mut store = MemoryVaultStore::default();
    let refresh_count = Cell::new(0_usize);
    let mut refresh_access_token = |_: &str, _: Option<&str>, _: &str| {
        refresh_count.set(refresh_count.get() + 1);
        Ok(CloudAccessToken {
            token: "new-access".to_string(),
            expires_at: Some(SystemTime::now() + Duration::from_secs(60 * 60)),
        })
    };

    let reused = credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "google_drive",
        &mut refresh_access_token,
    )
    .unwrap();
    assert_eq!(reused.access_token.as_deref(), Some("cached-access"));
    assert_eq!(refresh_count.get(), 0);

    let near_expiry_credentials = cloud_credentials_for_tokens(
        "google_drive",
        Some("almost-expired".to_string()),
        Some(SystemTime::now() + Duration::from_secs(60)),
        Some("refresh-token".to_string()),
    )
    .unwrap();
    cache_sync_credentials(&state, "google_drive", &near_expiry_credentials);

    let refreshed = credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "google_drive",
        &mut refresh_access_token,
    )
    .unwrap();
    assert_eq!(refreshed.access_token.as_deref(), Some("new-access"));
    assert_eq!(refresh_count.get(), 1);

    let reused_refreshed = credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "google_drive",
        &mut refresh_access_token,
    )
    .unwrap();
    assert_eq!(reused_refreshed.access_token.as_deref(), Some("new-access"));
    assert_eq!(refresh_count.get(), 1);
}

#[test]
fn google_access_token_refreshes_when_missing() {
    let state = AppState::new();
    let missing_access_credentials = cloud_credentials_for_tokens(
        "google_drive",
        None,
        None,
        Some("refresh-token".to_string()),
    )
    .unwrap();
    cache_sync_credentials(&state, "google_drive", &missing_access_credentials);
    let mut store = MemoryVaultStore::default();
    let refresh_count = Cell::new(0_usize);
    let mut refresh_access_token = |_: &str, _: Option<&str>, _: &str| {
        refresh_count.set(refresh_count.get() + 1);
        Ok(CloudAccessToken {
            token: "new-access".to_string(),
            expires_at: Some(SystemTime::now() + Duration::from_secs(60 * 60)),
        })
    };

    let refreshed = credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "google_drive",
        &mut refresh_access_token,
    )
    .unwrap();

    assert_eq!(refreshed.access_token.as_deref(), Some("new-access"));
    assert_eq!(refresh_count.get(), 1);
}
