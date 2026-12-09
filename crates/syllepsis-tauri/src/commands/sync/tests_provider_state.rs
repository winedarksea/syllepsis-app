use super::*;
use crate::secrets::test_support::MemoryVaultStore;
use crate::secrets::CachedSecretsVault;
use std::fs::{create_dir_all, write};
use tempfile::tempdir;

#[test]
fn cloud_provider_discovery_reads_both_state_layouts_and_the_active_marker() {
    let temp = tempdir().unwrap();
    let sync_dir = layout::sync_dir(temp.path());
    create_dir_all(&sync_dir).unwrap();
    write(sync_dir.join("managed-cloud-dropbox.json"), b"{}").unwrap();
    write(sync_dir.join("managed-cloud-dropbox.json.bak"), b"{}").unwrap();
    write(sync_dir.join("state-google_drive.json"), b"{}").unwrap();
    write(sync_dir.join("state-not_a_provider.json"), b"{}").unwrap();
    write(sync_dir.join("activity.jsonl"), b"{}").unwrap();
    write(
        sync_dir.join(syllepsis_core::sync::CLOUD_PROVIDER_MARKER_FILE),
        br#"{"provider":"onedrive"}"#,
    )
    .unwrap();

    let providers = cloud_providers_with_sync_state_for_book(temp.path()).unwrap();

    assert_eq!(providers, vec!["dropbox", "google_drive", "onedrive"]);
}

#[test]
fn truncated_active_provider_marker_is_treated_as_absent() {
    let temp = tempdir().unwrap();
    let sync_dir = layout::sync_dir(temp.path());
    create_dir_all(&sync_dir).unwrap();
    write(
        sync_dir.join(syllepsis_core::sync::CLOUD_PROVIDER_MARKER_FILE),
        b"{\"provi",
    )
    .unwrap();
    write(sync_dir.join("state-google_drive.json"), b"{}").unwrap();

    assert_eq!(
        active_cloud_provider_for_book_root(temp.path())
            .unwrap()
            .as_deref(),
        Some("google_drive"),
        "falls back to the absent-file inference and rewrites the marker"
    );
    assert!(std::fs::read_to_string(
        sync_dir.join(syllepsis_core::sync::CLOUD_PROVIDER_MARKER_FILE)
    )
    .unwrap()
    .contains("google_drive"));
}

#[test]
fn truncated_connection_markers_file_is_treated_as_absent_and_rewritten() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    write(&path, b"{\"providers\": [\"goo").unwrap();

    assert!(load_cloud_sync_connection_markers_from_path(&path)
        .unwrap()
        .is_empty());

    mark_cloud_sync_provider_connected_at_path(&path, "dropbox", true).unwrap();
    assert_eq!(
        load_cloud_sync_connection_markers_from_path(&path).unwrap(),
        BTreeSet::from(["dropbox".to_string()])
    );
}

/// Read permission removed: the file exists and is intact, it just cannot be read right now (the
/// same class as a Windows sharing violation). Reconnecting one provider must not drop the others.
#[cfg(unix)]
#[test]
fn unreadable_connection_markers_file_refuses_to_reconnect_instead_of_overwriting() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    let both = BTreeSet::from(["dropbox".to_string(), "google_drive".to_string()]);
    save_cloud_sync_connection_state_to_path(
        &path,
        &CloudSyncConnectionMarkers {
            providers: both.clone(),
            needs_reconnect: BTreeSet::new(),
        },
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();

    let reconnect = mark_cloud_sync_provider_connected_at_path(&path, "dropbox", true);
    let load = load_cloud_sync_connection_markers_from_path(&path);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();

    assert!(reconnect.is_err(), "{reconnect:?}");
    assert!(load.is_err(), "{load:?}");
    assert_eq!(
        load_cloud_sync_connection_markers_from_path(&path).unwrap(),
        both
    );
}

#[cfg(unix)]
#[test]
fn unreadable_active_provider_marker_is_an_error_not_a_reinference() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempdir().unwrap();
    save_active_cloud_provider_for_book_root(temp.path(), Some("dropbox")).unwrap();
    let sync_dir = layout::sync_dir(temp.path());
    write(sync_dir.join("state-google_drive.json"), b"{}").unwrap();
    let marker = sync_dir.join(syllepsis_core::sync::CLOUD_PROVIDER_MARKER_FILE);
    std::fs::set_permissions(&marker, std::fs::Permissions::from_mode(0o000)).unwrap();

    let active = active_cloud_provider_for_book_root(temp.path());
    std::fs::set_permissions(&marker, std::fs::Permissions::from_mode(0o600)).unwrap();

    assert!(active.is_err(), "{active:?}");
    assert!(std::fs::read_to_string(&marker)
        .unwrap()
        .contains("dropbox"));
}

#[test]
fn active_cloud_provider_marker_round_trips() {
    let temp = tempdir().unwrap();

    assert_eq!(
        active_cloud_provider_for_book_root(temp.path()).unwrap(),
        None
    );
    save_active_cloud_provider_for_book_root(temp.path(), Some("google_drive")).unwrap();
    assert_eq!(
        active_cloud_provider_for_book_root(temp.path())
            .unwrap()
            .as_deref(),
        Some("google_drive")
    );
    save_active_cloud_provider_for_book_root(temp.path(), None).unwrap();
    assert_eq!(
        active_cloud_provider_for_book_root(temp.path()).unwrap(),
        None
    );
}

#[test]
fn missing_active_marker_infers_single_known_cloud_provider() {
    let temp = tempdir().unwrap();
    let sync_dir = layout::sync_dir(temp.path());
    create_dir_all(&sync_dir).unwrap();
    write(sync_dir.join("state-google_drive.json"), b"{}").unwrap();

    assert_eq!(
        active_cloud_provider_for_book_root(temp.path())
            .unwrap()
            .as_deref(),
        Some("google_drive")
    );
    assert_eq!(
        active_cloud_provider_for_book_root(temp.path())
            .unwrap()
            .as_deref(),
        Some("google_drive")
    );
}

#[test]
fn missing_active_marker_does_not_guess_between_multiple_cloud_providers() {
    let temp = tempdir().unwrap();
    let sync_dir = layout::sync_dir(temp.path());
    create_dir_all(&sync_dir).unwrap();
    write(sync_dir.join("state-google_drive.json"), b"{}").unwrap();
    write(sync_dir.join("state-dropbox.json"), b"{}").unwrap();

    assert_eq!(
        active_cloud_provider_for_book_root(temp.path()).unwrap(),
        None
    );
}

#[test]
fn switching_the_active_provider_keeps_saved_remote_roots() {
    let temp = tempdir().unwrap();
    syllepsis_core::sync::save_cloud_remote_root(temp.path(), "dropbox", "/Syllepsis/a-1/")
        .unwrap();
    save_active_cloud_provider_for_book_root(temp.path(), Some("dropbox")).unwrap();
    save_active_cloud_provider_for_book_root(temp.path(), None).unwrap();

    assert_eq!(
        active_cloud_provider_for_book_root(temp.path()).unwrap(),
        None
    );
    assert_eq!(
        syllepsis_core::sync::saved_cloud_remote_root(temp.path(), "dropbox")
            .unwrap()
            .as_deref(),
        Some("/Syllepsis/a-1/")
    );
}

fn seed_sync_tokens(store: &mut MemoryVaultStore, provider: &str, tokens: SyncTokens) {
    CachedSecretsVault::default()
        .write_sync_tokens(store, provider, tokens)
        .unwrap();
}

fn google_tokens() -> SyncTokens {
    SyncTokens {
        access_token: Some("google-access".to_string()),
        refresh_token: Some("google-refresh".to_string()),
        access_token_expires_at_unix_seconds: None,
    }
}

#[test]
fn connected_marker_without_vault_tokens_is_needs_reconnect_and_persisted() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    mark_cloud_sync_provider_connected_at_path(&path, "google_drive", true).unwrap();
    mark_cloud_sync_provider_connected_at_path(&path, "dropbox", true).unwrap();
    let state = AppState::new();
    // Only Dropbox survived in the vault: Google's marker now points at nothing (reset vault).
    let mut store = MemoryVaultStore::default();
    seed_sync_tokens(
        &mut store,
        "dropbox",
        SyncTokens {
            access_token: Some("dropbox-access".to_string()),
            ..SyncTokens::default()
        },
    );

    let view = cloud_sync_connection_view_with_store(&state, &mut store, &path).unwrap();

    assert_eq!(
        view.needs_reconnect,
        BTreeSet::from(["google_drive".to_string()])
    );
    assert!(view.connected.contains("google_drive"));
    assert_eq!(
        load_cloud_sync_connection_state_from_path(&path)
            .unwrap()
            .needs_reconnect,
        BTreeSet::from(["google_drive".to_string()])
    );
}

#[test]
fn recorded_auth_expiry_is_persisted_only_for_connected_providers() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    mark_cloud_sync_provider_connected_at_path(&path, "google_drive", true).unwrap();
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    seed_sync_tokens(&mut store, "google_drive", google_tokens());
    record_cloud_sync_provider_needs_reconnect(&state, "google_drive");
    record_cloud_sync_provider_needs_reconnect(&state, "onedrive");

    let view = cloud_sync_connection_view_with_store(&state, &mut store, &path).unwrap();

    assert_eq!(
        view.needs_reconnect,
        BTreeSet::from(["google_drive".to_string()])
    );
    // A restarted process (fresh AppState) still sees the flag.
    let restarted = AppState::new();
    let view_after_restart =
        cloud_sync_connection_view_with_store(&restarted, &mut store, &path).unwrap();
    assert!(view_after_restart.needs_reconnect.contains("google_drive"));
}

#[test]
fn successful_connect_clears_needs_reconnect() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    mark_cloud_sync_provider_connected_at_path(&path, "google_drive", true).unwrap();
    add_cloud_sync_providers_needing_reconnect_at_path(
        &path,
        &BTreeSet::from(["google_drive".to_string()]),
    )
    .unwrap();

    mark_cloud_sync_provider_connected_at_path(&path, "google_drive", true).unwrap();

    let markers = load_cloud_sync_connection_state_from_path(&path).unwrap();
    assert!(markers.providers.contains("google_drive"));
    assert!(markers.needs_reconnect.is_empty());
}

#[test]
fn unreadable_vault_shows_needs_reconnect_without_persisting_it() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    mark_cloud_sync_provider_connected_at_path(&path, "google_drive", true).unwrap();
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    store.fail_vault_reads("keychain prompt cancelled");

    let view = cloud_sync_connection_view_with_store(&state, &mut store, &path).unwrap();

    assert!(view.needs_reconnect.contains("google_drive"));
    assert!(load_cloud_sync_connection_state_from_path(&path)
        .unwrap()
        .needs_reconnect
        .is_empty());
}

#[test]
fn disconnect_reports_revoke_failure_and_still_deletes_local_tokens() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    mark_cloud_sync_provider_connected_at_path(&path, "google_drive", true).unwrap();
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    seed_sync_tokens(&mut store, "google_drive", google_tokens());
    let mut revoked_with = None;
    let mut failing_revoke = |provider: &str, tokens: &RevocableTokens| {
        revoked_with = Some((provider.to_string(), tokens.clone()));
        Err("Google revoke request failed: offline".to_string())
    };

    let result = disconnect_cloud_sync_provider_with(
        &state,
        &mut store,
        &path,
        "google_drive",
        &mut failing_revoke,
    )
    .unwrap();

    assert!(!result.revoked);
    let revoke_error = result.revoke_error.expect("revoke failure is surfaced");
    assert!(
        revoke_error.contains("myaccount.google.com/permissions"),
        "{revoke_error}"
    );
    assert!(!result.status.connected);
    let (provider, tokens) = revoked_with.expect("revoke was attempted");
    assert_eq!(provider, "google_drive");
    assert_eq!(tokens.refresh_token.as_deref(), Some("google-refresh"));
    assert!(CachedSecretsVault::default()
        .read_sync_tokens(&mut store, "google_drive")
        .unwrap()
        .is_none());
    assert!(!load_cloud_sync_connection_markers_from_path(&path)
        .unwrap()
        .contains("google_drive"));
}

#[test]
fn disconnect_reports_successful_revoke() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    seed_sync_tokens(&mut store, "google_drive", google_tokens());
    let mut succeeding_revoke = |_: &str, _: &RevocableTokens| Ok(());

    let result = disconnect_cloud_sync_provider_with(
        &state,
        &mut store,
        &path,
        "google_drive",
        &mut succeeding_revoke,
    )
    .unwrap();

    assert!(result.revoked);
    assert_eq!(result.revoke_error, None);
}

#[test]
fn disconnect_without_stored_tokens_does_not_attempt_a_revoke() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    let mut unexpected_revoke =
        |_: &str, _: &RevocableTokens| -> Result<(), String> { panic!("nothing to revoke") };

    let result = disconnect_cloud_sync_provider_with(
        &state,
        &mut store,
        &path,
        "dropbox",
        &mut unexpected_revoke,
    )
    .unwrap();

    assert!(!result.revoked);
    assert_eq!(result.revoke_error, None);
}

#[test]
fn disconnect_still_revokes_when_the_connection_marker_cannot_be_written() {
    let temp = tempdir().unwrap();
    // A directory where the markers file belongs: reading it is an error, not "absent".
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    create_dir_all(&path).unwrap();
    let state = AppState::new();
    let mut store = MemoryVaultStore::default();
    seed_sync_tokens(&mut store, "google_drive", google_tokens());
    let mut revoke_count = 0;
    let mut succeeding_revoke = |_: &str, _: &RevocableTokens| {
        revoke_count += 1;
        Ok(())
    };

    let result = disconnect_cloud_sync_provider_with(
        &state,
        &mut store,
        &path,
        "google_drive",
        &mut succeeding_revoke,
    )
    .unwrap();

    assert_eq!(revoke_count, 1);
    assert!(result.revoked);
    assert!(result.cleanup_error.is_some());
    // The marker still lists the provider, now without tokens.
    assert!(result.status.connected && result.status.needs_reconnect);
    assert!(CachedSecretsVault::default()
        .read_sync_tokens(&mut store, "google_drive")
        .unwrap()
        .is_none());
}
