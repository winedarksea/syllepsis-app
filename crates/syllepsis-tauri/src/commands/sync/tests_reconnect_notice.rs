use super::*;
use crate::secrets::test_support::MemoryVaultStore;
use tempfile::{tempdir, TempDir};

/// A markers file listing `provider` as connected, and a vault holding a token for it.
fn connected_provider_fixture(provider: &str) -> (TempDir, PathBuf, MemoryVaultStore) {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    mark_cloud_sync_provider_connected_at_path(&path, provider, true).unwrap();
    let mut store = MemoryVaultStore::default();
    let state = AppState::new();
    write_tokens_into_store(&state, &mut store, provider);
    (temp, path, store)
}

fn write_tokens_into_store(state: &AppState, store: &mut MemoryVaultStore, provider: &str) {
    state
        .secrets_vault_cache
        .lock()
        .unwrap()
        .write_sync_tokens(
            store,
            provider,
            SyncTokens {
                access_token: Some("access".to_string()),
                refresh_token: Some("refresh".to_string()),
                access_token_expires_at_unix_seconds: None,
            },
        )
        .unwrap();
}

#[test]
fn failed_pass_with_a_recorded_lost_grant_produces_a_reconnect_notice() {
    let (_temp, path, mut store) = connected_provider_fixture("google_drive");
    let state = AppState::new();
    record_cloud_sync_provider_needs_reconnect(&state, "google_drive");

    let notice = reconnect_needed_notice_after_failed_pass_with_store(
        &state,
        &mut store,
        &path,
        "google_drive",
    )
    .unwrap()
    .expect("a recorded lost grant should produce a notice");

    assert_eq!(notice.provider, "google_drive");
    assert_eq!(
        notice.display_name,
        descriptor_for("google_drive").unwrap().display_name
    );
}

#[test]
fn failed_pass_for_a_provider_whose_grant_is_intact_produces_no_notice() {
    let (_temp, path, mut store) = connected_provider_fixture("google_drive");
    let state = AppState::new();
    record_cloud_sync_provider_needs_reconnect(&state, "dropbox");

    assert_eq!(
        reconnect_needed_notice_after_failed_pass_with_store(
            &state,
            &mut store,
            &path,
            "google_drive"
        )
        .unwrap(),
        None
    );
}

#[test]
fn reconnecting_clears_the_reconnect_notice() {
    let (_temp, path, mut store) = connected_provider_fixture("google_drive");
    let state = AppState::new();
    record_cloud_sync_provider_needs_reconnect(&state, "google_drive");
    clear_recorded_cloud_sync_provider_needs_reconnect(&state, "google_drive");

    assert_eq!(
        reconnect_needed_notice_after_failed_pass_with_store(
            &state,
            &mut store,
            &path,
            "google_drive"
        )
        .unwrap(),
        None
    );
}

#[test]
fn failed_pass_with_an_unreadable_vault_produces_a_notice_without_persisting_a_flag() {
    let (_temp, path, _) = connected_provider_fixture("dropbox");
    let mut unreadable_store = MemoryVaultStore::default();
    unreadable_store.fail_vault_reads("keychain prompt cancelled");
    let state = AppState::new();

    let notice = reconnect_needed_notice_after_failed_pass_with_store(
        &state,
        &mut unreadable_store,
        &path,
        "dropbox",
    )
    .unwrap();

    assert_eq!(
        notice.map(|notice| notice.provider).as_deref(),
        Some("dropbox")
    );
    // A transient keychain failure is shown, never written down.
    let markers = load_cloud_sync_connection_state_from_path(&path).unwrap();
    assert!(markers.needs_reconnect.is_empty());
    assert!(state
        .cloud_sync_providers_needing_reconnect
        .lock()
        .unwrap()
        .is_empty());
}

#[test]
fn notice_for_an_unknown_provider_is_an_error() {
    let (_temp, path, mut store) = connected_provider_fixture("google_drive");

    assert!(reconnect_needed_notice_after_failed_pass_with_store(
        &AppState::new(),
        &mut store,
        &path,
        "not_a_provider"
    )
    .is_err());
}
