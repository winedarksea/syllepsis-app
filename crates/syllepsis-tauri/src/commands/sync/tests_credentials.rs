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
                access_token_expires_at_unix_seconds: None,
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

    assert!(
        matches!(error, CloudCredentialsError::NotConnected { .. }),
        "unexpected error: {error}"
    );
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
    // The vault holds the same grant: a refreshed token is only cached while it does.
    let mut store = MemoryVaultStore::default();
    seed_expired_google_tokens(&mut store, "refresh-token");
    let refresh_count = Cell::new(0_usize);
    let mut refresh_access_token = |_: &str, _: Option<&str>, _: &str| {
        refresh_count.set(refresh_count.get() + 1);
        Ok(CloudAccessToken {
            token: "new-access".to_string(),
            expires_at: Some(SystemTime::now() + Duration::from_secs(60 * 60)),
            rotated_refresh_token: None,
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
            rotated_refresh_token: None,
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

const ONE_HOUR: Duration = Duration::from_secs(60 * 60);

/// Seed Google tokens whose access token is already expired, so the next read must refresh.
fn seed_expired_google_tokens(store: &mut MemoryVaultStore, refresh_token: &str) {
    CachedSecretsVault::default()
        .write_sync_tokens(
            store,
            "google_drive",
            SyncTokens {
                access_token: Some("expired-access".to_string()),
                refresh_token: Some(refresh_token.to_string()),
                access_token_expires_at_unix_seconds: Some(1),
            },
        )
        .unwrap();
}

/// What a fresh process would find in the vault.
fn stored_tokens(store: &mut MemoryVaultStore, provider: &str) -> SyncTokens {
    CachedSecretsVault::default()
        .read_sync_tokens(store, provider)
        .unwrap()
        .unwrap()
}

fn recorded_needs_reconnect(state: &AppState) -> BTreeSet<String> {
    state
        .cloud_sync_providers_needing_reconnect
        .lock()
        .unwrap()
        .clone()
}

#[test]
fn invalid_grant_on_refresh_sets_needs_reconnect() {
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    seed_expired_google_tokens(&mut store, "revoked-refresh");
    let mut refresh_access_token = |_: &str, _: Option<&str>, _: &str| {
        Err(classify_oauth_token_http_failure(
            400,
            r#"{"error":"invalid_grant","error_description":"Token has been expired or revoked."}"#,
            "refresh returned 400".to_string(),
        ))
    };

    let error = credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "google_drive",
        &mut refresh_access_token,
    )
    .unwrap_err();

    assert!(
        matches!(error, CloudCredentialsError::AuthExpired { .. }),
        "{error}"
    );
    assert!(recorded_needs_reconnect(&state).contains("google_drive"));
}

#[test]
fn transient_refresh_failure_does_not_set_needs_reconnect() {
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    seed_expired_google_tokens(&mut store, "refresh-token");
    let mut refresh_access_token = |_: &str, _: Option<&str>, _: &str| {
        Err(OAuthTokenRequestError::transient("connection reset"))
    };

    let error = credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "google_drive",
        &mut refresh_access_token,
    )
    .unwrap_err();

    assert!(
        matches!(error, CloudCredentialsError::Unavailable { .. }),
        "{error}"
    );
    assert!(recorded_needs_reconnect(&state).is_empty());
}

#[test]
fn missing_vault_tokens_record_needs_reconnect() {
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    let mut refresh_access_token =
        |_: &str, _: Option<&str>, _: &str| panic!("nothing to refresh without tokens");

    let error = credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "google_drive",
        &mut refresh_access_token,
    )
    .unwrap_err();

    assert!(matches!(error, CloudCredentialsError::NotConnected { .. }));
    assert!(recorded_needs_reconnect(&state).contains("google_drive"));
}

#[test]
fn rotated_refresh_token_and_refreshed_access_token_are_persisted_to_the_vault() {
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    seed_expired_google_tokens(&mut store, "old-refresh");
    let refreshed_expiry = SystemTime::now() + ONE_HOUR;
    let mut refresh_access_token = |_: &str, _: Option<&str>, refresh_token: &str| {
        assert_eq!(refresh_token, "old-refresh");
        Ok(CloudAccessToken {
            token: "new-access".to_string(),
            expires_at: Some(refreshed_expiry),
            rotated_refresh_token: Some("rotated-refresh".to_string()),
        })
    };

    let credentials = credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "google_drive",
        &mut refresh_access_token,
    )
    .unwrap();

    assert_eq!(
        credentials.refresh_token.as_deref(),
        Some("rotated-refresh")
    );
    let persisted = stored_tokens(&mut store, "google_drive");
    assert_eq!(persisted.access_token.as_deref(), Some("new-access"));
    assert_eq!(persisted.refresh_token.as_deref(), Some("rotated-refresh"));
    let expected_expiry_seconds = refreshed_expiry
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert_eq!(
        persisted.access_token_expires_at_unix_seconds,
        Some(expected_expiry_seconds)
    );
}

#[test]
fn refreshed_access_token_is_persisted_when_refresh_token_is_not_rotated() {
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    seed_expired_google_tokens(&mut store, "kept-refresh");
    let mut refresh_access_token = |_: &str, _: Option<&str>, _: &str| {
        Ok(CloudAccessToken {
            token: "new-access".to_string(),
            expires_at: Some(SystemTime::now() + ONE_HOUR),
            rotated_refresh_token: None,
        })
    };

    credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "google_drive",
        &mut refresh_access_token,
    )
    .unwrap();

    let persisted = stored_tokens(&mut store, "google_drive");
    assert_eq!(persisted.access_token.as_deref(), Some("new-access"));
    assert_eq!(persisted.refresh_token.as_deref(), Some("kept-refresh"));
    assert!(persisted.access_token_expires_at_unix_seconds.is_some());
}

#[test]
fn refresh_write_back_skips_a_vault_whose_grant_changed_meanwhile() {
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    // The process cache still holds the old grant while the vault was disconnected (emptied):
    // the write-back must not resurrect tokens the user just deleted.
    let stale_credentials =
        cloud_credentials_for_tokens("google_drive", None, None, Some("old-refresh".to_string()))
            .unwrap();
    cache_sync_credentials(&state, "google_drive", &stale_credentials);
    let mut refresh_access_token = |_: &str, _: Option<&str>, _: &str| {
        Ok(CloudAccessToken {
            token: "new-access".to_string(),
            expires_at: Some(SystemTime::now() + ONE_HOUR),
            rotated_refresh_token: None,
        })
    };

    credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "google_drive",
        &mut refresh_access_token,
    )
    .unwrap();

    assert!(CachedSecretsVault::default()
        .read_sync_tokens(&mut store, "google_drive")
        .unwrap()
        .is_none());
}

#[test]
fn persisted_unexpired_access_token_is_reused_after_restart_without_refreshing() {
    let mut store = MemoryVaultStore::default();
    let persisted_credentials = cloud_credentials_for_tokens(
        "google_drive",
        Some("persisted-access".to_string()),
        Some(SystemTime::now() + ONE_HOUR),
        Some("refresh-token".to_string()),
    )
    .unwrap();
    CachedSecretsVault::default()
        .write_sync_tokens(
            &mut store,
            "google_drive",
            sync_tokens_for_credentials(&persisted_credentials),
        )
        .unwrap();
    // A new AppState stands in for a restarted process: both caches are cold.
    let state = AppState::new();
    let mut refresh_access_token = |_: &str, _: Option<&str>, _: &str| {
        panic!("a persisted, unexpired access token must not be refreshed")
    };

    let credentials = credentials_for_with_store_and_refresh(
        &state,
        &mut store,
        "google_drive",
        &mut refresh_access_token,
    )
    .unwrap();

    assert_eq!(
        credentials.access_token.as_deref(),
        Some("persisted-access")
    );
}
