//! Android's Play Services Drive source, driven through a fake authorizer on desktop.

use std::sync::Mutex;

use super::*;
use crate::secrets::test_support::MemoryVaultStore;
use tempfile::tempdir;

const MINUTE: Duration = Duration::from_secs(60);

/// Answers silent and interactive requests from settable responses and records every call.
pub(super) struct FakeAuthorizer {
    silent_response: Mutex<Result<String, NativeDriveAuthorizationError>>,
    interactive_response: Mutex<Result<String, NativeDriveAuthorizationError>>,
    silent_calls: Mutex<usize>,
    interactive_calls: Mutex<usize>,
    cleared_tokens: Mutex<Vec<String>>,
}

impl FakeAuthorizer {
    pub(super) fn silently(response: Result<&str, NativeDriveAuthorizationError>) -> Self {
        Self {
            silent_response: Mutex::new(response.map(str::to_string)),
            interactive_response: Mutex::new(Err(NativeDriveAuthorizationError::Failed(
                "interactive not expected".to_string(),
            ))),
            silent_calls: Mutex::new(0),
            interactive_calls: Mutex::new(0),
            cleared_tokens: Mutex::new(Vec::new()),
        }
    }

    pub(super) fn interactively(
        self,
        response: Result<&str, NativeDriveAuthorizationError>,
    ) -> Self {
        *self.interactive_response.lock().unwrap() = response.map(str::to_string);
        self
    }

    pub(super) fn set_silent_token(&self, token: &str) {
        *self.silent_response.lock().unwrap() = Ok(token.to_string());
    }

    pub(super) fn set_silent_response(
        &self,
        response: Result<&str, NativeDriveAuthorizationError>,
    ) {
        *self.silent_response.lock().unwrap() = response.map(str::to_string);
    }

    pub(super) fn silent_calls(&self) -> usize {
        *self.silent_calls.lock().unwrap()
    }

    pub(super) fn cleared_tokens(&self) -> Vec<String> {
        self.cleared_tokens.lock().unwrap().clone()
    }
}

impl NativeGoogleDriveAuthorizer for FakeAuthorizer {
    fn authorize(&self, interactive: bool) -> Result<String, NativeDriveAuthorizationError> {
        if interactive {
            *self.interactive_calls.lock().unwrap() += 1;
            self.interactive_response.lock().unwrap().clone()
        } else {
            *self.silent_calls.lock().unwrap() += 1;
            self.silent_response.lock().unwrap().clone()
        }
    }

    fn clear_token(&self, access_token: &str) -> Result<(), String> {
        self.cleared_tokens
            .lock()
            .unwrap()
            .push(access_token.to_string());
        Ok(())
    }
}

fn is_google_drive(provider: &str) -> bool {
    provider == "google_drive"
}

/// What `credentials_for` does on Android, minus the installed-authorizer lookup.
pub(super) fn native_credentials(
    state: &AppState,
    authorizer: &dyn NativeGoogleDriveAuthorizer,
    now: SystemTime,
) -> Result<CloudCredentials, CloudCredentialsError> {
    let result = native_google_drive_credentials_with(state, authorizer, true, now);
    record_needs_reconnect_if_grant_lost(state, "google_drive", result)
}

#[test]
fn consent_required_is_auth_expired_and_shows_needs_reconnect() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    mark_cloud_sync_provider_connected_at_path(&path, "google_drive", true).unwrap();
    let state = AppState::new();
    let authorizer = FakeAuthorizer::silently(Err(NativeDriveAuthorizationError::ConsentRequired));

    let error = native_credentials(&state, &authorizer, SystemTime::now()).unwrap_err();

    assert!(
        matches!(error, CloudCredentialsError::AuthExpired { .. }),
        "{error}"
    );
    let view = cloud_sync_connection_view_with_store_and_native_providers(
        &state,
        &mut MemoryVaultStore::default(),
        &path,
        is_google_drive,
    )
    .unwrap();
    assert!(view.needs_reconnect.contains("google_drive"));
}

#[test]
fn failed_authorization_is_transient_and_does_not_flag_reconnect() {
    let state = AppState::new();
    let authorizer = FakeAuthorizer::silently(Err(NativeDriveAuthorizationError::Failed(
        "Play services unavailable".to_string(),
    )));

    let error = native_credentials(&state, &authorizer, SystemTime::now()).unwrap_err();

    assert!(
        matches!(error, CloudCredentialsError::Unavailable { .. }),
        "{error}"
    );
    assert!(state
        .cloud_sync_providers_needing_reconnect
        .lock()
        .unwrap()
        .is_empty());
}

#[test]
fn cached_token_is_reused_within_its_assumed_lifetime_and_re_fetched_after() {
    let state = AppState::new();
    let authorizer = FakeAuthorizer::silently(Ok("first-token"));
    let start = SystemTime::now();

    let first = native_credentials(&state, &authorizer, start).unwrap();
    authorizer.set_silent_token("second-token");
    let within_lifetime = start + ANDROID_DRIVE_ACCESS_TOKEN_ASSUMED_LIFETIME - MINUTE;
    let reused = native_credentials(&state, &authorizer, within_lifetime).unwrap();
    let past_lifetime = start + ANDROID_DRIVE_ACCESS_TOKEN_ASSUMED_LIFETIME + MINUTE;
    let refetched = native_credentials(&state, &authorizer, past_lifetime).unwrap();

    assert_eq!(first.access_token.as_deref(), Some("first-token"));
    assert_eq!(reused.access_token.as_deref(), Some("first-token"));
    assert_eq!(refetched.access_token.as_deref(), Some("second-token"));
    assert_eq!(authorizer.silent_calls(), 2);
    // Play Services owns the grant: nothing long-lived is held.
    assert_eq!(refetched.refresh_token, None);
    assert_eq!(refetched.client_secret, None);
}

#[test]
fn disconnected_provider_is_not_connected_without_asking_play_services() {
    let state = AppState::new();
    let authorizer = FakeAuthorizer::silently(Ok("live-token"));

    let error = native_google_drive_credentials_with(&state, &authorizer, false, SystemTime::now())
        .unwrap_err();

    assert!(matches!(error, CloudCredentialsError::NotConnected { .. }));
    assert_eq!(authorizer.silent_calls(), 0);
}

#[test]
fn natively_authorized_provider_is_exempt_from_the_missing_vault_token_check() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    mark_cloud_sync_provider_connected_at_path(&path, "google_drive", true).unwrap();
    mark_cloud_sync_provider_connected_at_path(&path, "dropbox", true).unwrap();
    let state = AppState::new();

    let view = cloud_sync_connection_view_with_store_and_native_providers(
        &state,
        &mut MemoryVaultStore::default(),
        &path,
        is_google_drive,
    )
    .unwrap();
    let mut unreadable_store = MemoryVaultStore::default();
    unreadable_store.fail_vault_reads("keychain prompt cancelled");
    let unreadable_view = cloud_sync_connection_view_with_store_and_native_providers(
        &AppState::new(),
        &mut unreadable_store,
        &path,
        is_google_drive,
    )
    .unwrap();

    assert_eq!(
        view.needs_reconnect,
        BTreeSet::from(["dropbox".to_string()])
    );
    assert!(!unreadable_view.needs_reconnect.contains("google_drive"));
}

#[test]
fn connect_clears_the_stale_token_marks_connected_and_clears_needs_reconnect() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    mark_cloud_sync_provider_connected_at_path(&path, "google_drive", true).unwrap();
    add_cloud_sync_providers_needing_reconnect_at_path(
        &path,
        &BTreeSet::from(["google_drive".to_string()]),
    )
    .unwrap();
    let state = AppState::new();
    record_cloud_sync_provider_needs_reconnect(&state, "google_drive");
    let authorizer = FakeAuthorizer::silently(Ok("revoked-elsewhere")).interactively(Ok("fresh"));

    let status =
        connect_native_google_drive_with(&state, &authorizer, &path, SystemTime::now()).unwrap();

    assert!(status.connected && !status.needs_reconnect);
    assert_eq!(authorizer.cleared_tokens(), vec!["revoked-elsewhere"]);
    let markers = load_cloud_sync_connection_state_from_path(&path).unwrap();
    assert!(markers.providers.contains("google_drive"));
    assert!(markers.needs_reconnect.is_empty());
    assert!(state
        .cloud_sync_providers_needing_reconnect
        .lock()
        .unwrap()
        .is_empty());
    let cached = cached_sync_credentials(&state, "google_drive").unwrap();
    assert_eq!(cached.access_token.as_deref(), Some("fresh"));
}

#[test]
fn declined_consent_fails_the_connect_and_leaves_the_provider_disconnected() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    let state = AppState::new();
    let authorizer = FakeAuthorizer::silently(Err(NativeDriveAuthorizationError::ConsentRequired))
        .interactively(Err(NativeDriveAuthorizationError::Failed(
            "Google Drive authorization was cancelled".to_string(),
        )));

    let error = connect_native_google_drive_with(&state, &authorizer, &path, SystemTime::now())
        .unwrap_err();

    assert!(error.contains("cancelled"), "{error}");
    assert!(!load_cloud_sync_connection_markers_from_path(&path)
        .unwrap()
        .contains("google_drive"));
}

/// The production Android disconnect, with the network revoke injected.
fn disconnect_natively(
    authorizer: &FakeAuthorizer,
    revoke_google_token: &mut impl FnMut(&str) -> Result<(), String>,
) -> CloudSyncDisconnectResult {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    mark_cloud_sync_provider_connected_at_path(&path, "google_drive", true).unwrap();
    disconnect_natively_at(&AppState::new(), &path, authorizer, revoke_google_token)
}

fn disconnect_natively_at(
    state: &AppState,
    markers_path: &Path,
    authorizer: &dyn NativeGoogleDriveAuthorizer,
    revoke_google_token: &mut impl FnMut(&str) -> Result<(), String>,
) -> CloudSyncDisconnectResult {
    let token_lookup = native_google_drive_revocable_tokens(state, authorizer);
    disconnect_cloud_sync_provider_after_token_lookup(
        state,
        &mut MemoryVaultStore::default(),
        markers_path,
        "google_drive",
        token_lookup,
        &mut |_: &str, tokens: &RevocableTokens| {
            revoke_native_google_drive_grant_with(authorizer, tokens, revoke_google_token)
        },
    )
    .unwrap()
}

#[test]
fn disconnect_revokes_the_current_play_services_token_then_clears_it() {
    let authorizer = FakeAuthorizer::silently(Ok("current-token"));
    let mut revoked_tokens = Vec::new();

    let result = disconnect_natively(&authorizer, &mut |token: &str| {
        revoked_tokens.push(token.to_string());
        Ok(())
    });

    assert!(result.revoked);
    assert_eq!(result.revoke_error, None);
    assert_eq!(revoked_tokens, vec!["current-token"]);
    assert_eq!(authorizer.cleared_tokens(), vec!["current-token"]);
}

#[test]
fn disconnect_without_a_grant_has_nothing_to_revoke() {
    let authorizer = FakeAuthorizer::silently(Err(NativeDriveAuthorizationError::ConsentRequired));

    let result = disconnect_natively(&authorizer, &mut |_: &str| panic!("nothing to revoke"));

    assert!(!result.revoked);
    assert_eq!(result.revoke_error, None);
    assert!(!result.status.connected);
}

#[test]
fn disconnect_reports_a_failed_token_lookup_or_revoke() {
    let lookup_fails = FakeAuthorizer::silently(Err(NativeDriveAuthorizationError::Failed(
        "Play services unavailable".to_string(),
    )));
    let revoke_fails = FakeAuthorizer::silently(Ok("current-token"));

    let after_lookup_failure =
        disconnect_natively(&lookup_fails, &mut |_: &str| panic!("no token to revoke"));
    let after_revoke_failure =
        disconnect_natively(&revoke_fails, &mut |_: &str| Err("offline".to_string()));

    for result in [after_lookup_failure, after_revoke_failure] {
        assert!(!result.revoked);
        let message = result
            .revoke_error
            .expect("the user is told to check by hand");
        assert!(
            message.contains("myaccount.google.com/permissions"),
            "{message}"
        );
    }
    // A failed revoke still drops Play Services' copy.
    assert_eq!(revoke_fails.cleared_tokens(), vec!["current-token"]);
}

#[test]
fn disconnect_with_a_failed_lookup_still_revokes_and_clears_the_cached_token() {
    let state = AppState::new();
    let authorizer = FakeAuthorizer::silently(Ok("cached-token"));
    native_credentials(&state, &authorizer, SystemTime::now()).unwrap();
    authorizer.set_silent_response(Err(NativeDriveAuthorizationError::Failed(
        "Play services unavailable".to_string(),
    )));
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    mark_cloud_sync_provider_connected_at_path(&path, "google_drive", true).unwrap();
    let mut revoked_tokens = Vec::new();

    let result = disconnect_natively_at(&state, &path, &authorizer, &mut |token: &str| {
        revoked_tokens.push(token.to_string());
        Ok(())
    });

    assert!(result.revoked);
    assert_eq!(revoked_tokens, vec!["cached-token"]);
    assert_eq!(authorizer.cleared_tokens(), vec!["cached-token"]);
    assert_eq!(cached_sync_credentials(&state, "google_drive"), None);
}

/// Disconnects and reconnects from inside the first silent authorize, as a user could while a
/// background pass waits on Play Services, then returns the old grant's token.
struct ReconnectsDuringSilentAuthorize<'a> {
    state: &'a AppState,
    markers_path: PathBuf,
    reconnect_authorizer: FakeAuthorizer,
    reconnected: Mutex<bool>,
}

impl NativeGoogleDriveAuthorizer for ReconnectsDuringSilentAuthorize<'_> {
    fn authorize(&self, interactive: bool) -> Result<String, NativeDriveAuthorizationError> {
        assert!(!interactive);
        let mut reconnected = self.reconnected.lock().unwrap();
        if !*reconnected {
            *reconnected = true;
            disconnect_natively_at(
                self.state,
                &self.markers_path,
                &self.reconnect_authorizer,
                &mut |_: &str| Ok(()),
            );
            connect_native_google_drive_with(
                self.state,
                &self.reconnect_authorizer,
                &self.markers_path,
                SystemTime::now(),
            )
            .unwrap();
        }
        Ok("old-grant-token".to_string())
    }

    fn clear_token(&self, _access_token: &str) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn silent_fetch_overlapping_a_disconnect_and_reconnect_does_not_overwrite_the_new_token() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    mark_cloud_sync_provider_connected_at_path(&path, "google_drive", true).unwrap();
    let state = AppState::new();
    let authorizer = ReconnectsDuringSilentAuthorize {
        state: &state,
        markers_path: path.clone(),
        reconnect_authorizer: FakeAuthorizer::silently(Err(
            NativeDriveAuthorizationError::ConsentRequired,
        ))
        .interactively(Ok("new-grant-token")),
        reconnected: Mutex::new(false),
    };

    let served = native_credentials(&state, &authorizer, SystemTime::now()).unwrap();

    // The pass that asked still gets an answer, but the cache keeps the reconnect's token.
    assert_eq!(served.access_token.as_deref(), Some("old-grant-token"));
    let cached = cached_sync_credentials(&state, "google_drive").unwrap();
    assert_eq!(cached.access_token.as_deref(), Some("new-grant-token"));
}

#[test]
fn connect_start_variants_serialize_with_a_kind_tag() {
    let completed = CloudSyncConnectStart::Completed {
        status: CloudSyncProviderStatus {
            provider: "google_drive".to_string(),
            display_name: "Google Drive".to_string(),
            connected: true,
            needs_reconnect: false,
            requires_loro: true,
            active_for_current_book: false,
        },
    };
    let browser = CloudSyncConnectStart::BrowserAuthorization {
        provider: "dropbox".to_string(),
        auth_url: "https://example.invalid/auth".to_string(),
        redirect_uri: "http://127.0.0.1/oauth-callback".to_string(),
        state: "csrf".to_string(),
    };

    let completed_json = serde_json::to_value(&completed).unwrap();
    let browser_json = serde_json::to_value(&browser).unwrap();

    assert_eq!(completed_json["kind"], "completed");
    assert_eq!(completed_json["status"]["provider"], "google_drive");
    assert_eq!(completed_json["status"]["connected"], true);
    assert_eq!(browser_json["kind"], "browser_authorization");
    assert_eq!(browser_json["auth_url"], "https://example.invalid/auth");
}
