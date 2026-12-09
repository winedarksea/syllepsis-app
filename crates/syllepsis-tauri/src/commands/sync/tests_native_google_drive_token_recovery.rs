//! Recovering from a Play Services token Google rejects, with the network check injected.

use super::tests_native_google_drive::{native_credentials, FakeAuthorizer};
use super::*;

fn rejects(token: &'static str) -> impl FnMut(&str) -> Result<GoogleAccessTokenCheck, String> {
    move |checked: &str| {
        assert_eq!(checked, token, "the cached token is the one checked");
        Ok(GoogleAccessTokenCheck::Rejected)
    }
}

/// A state whose cache holds `token`, served by Play Services as a normal pass would get it.
fn state_with_cached_token(authorizer: &FakeAuthorizer, token: &str) -> AppState {
    let state = AppState::new();
    authorizer.set_silent_token(token);
    native_credentials(&state, authorizer, SystemTime::now()).unwrap();
    state
}

fn recover(
    state: &AppState,
    authorizer: &dyn NativeGoogleDriveAuthorizer,
    check_access_token: &mut impl FnMut(&str) -> Result<GoogleAccessTokenCheck, String>,
) -> NativeDriveTokenRecovery {
    recover_rejected_native_google_drive_token_with(
        state,
        authorizer,
        true,
        check_access_token,
        SystemTime::now(),
    )
}

fn cached_access_token(state: &AppState) -> Option<String> {
    cached_sync_credentials(state, "google_drive").and_then(|credentials| credentials.access_token)
}

fn recorded_needs_reconnect(state: &AppState) -> bool {
    state
        .cloud_sync_providers_needing_reconnect
        .lock()
        .unwrap()
        .contains("google_drive")
}

#[test]
fn rejected_token_is_cleared_and_replaced_by_a_fresh_silent_token() {
    let authorizer = FakeAuthorizer::silently(Ok("unused"));
    let state = state_with_cached_token(&authorizer, "revoked-token");
    authorizer.set_silent_token("fresh-token");

    let outcome = recover(&state, &authorizer, &mut rejects("revoked-token"));

    assert_eq!(outcome, NativeDriveTokenRecovery::TokenReplaced);
    assert_eq!(authorizer.cleared_tokens(), vec!["revoked-token"]);
    assert_eq!(cached_access_token(&state).as_deref(), Some("fresh-token"));
    assert!(!recorded_needs_reconnect(&state));
}

#[test]
fn rejected_token_with_consent_gone_records_needs_reconnect() {
    let authorizer = FakeAuthorizer::silently(Ok("unused"));
    let state = state_with_cached_token(&authorizer, "revoked-token");
    authorizer.set_silent_response(Err(NativeDriveAuthorizationError::ConsentRequired));

    let outcome = recover(&state, &authorizer, &mut rejects("revoked-token"));

    assert_eq!(outcome, NativeDriveTokenRecovery::ConsentRequired);
    assert_eq!(authorizer.cleared_tokens(), vec!["revoked-token"]);
    assert_eq!(cached_access_token(&state), None);
    assert!(recorded_needs_reconnect(&state));
}

#[test]
fn play_services_returning_the_rejected_token_again_is_not_cached() {
    let authorizer = FakeAuthorizer::silently(Ok("unused"));
    let state = state_with_cached_token(&authorizer, "revoked-token");

    let outcome = recover(&state, &authorizer, &mut rejects("revoked-token"));

    assert_eq!(outcome, NativeDriveTokenRecovery::ReauthorizeFailed);
    assert_eq!(cached_access_token(&state), None);
    assert!(!recorded_needs_reconnect(&state));
}

#[test]
fn accepted_token_or_a_failed_check_changes_nothing() {
    let authorizer = FakeAuthorizer::silently(Ok("unused"));
    let state = state_with_cached_token(&authorizer, "live-token");
    let silent_calls_before = authorizer.silent_calls();

    let accepted = recover(&state, &authorizer, &mut |_: &str| {
        Ok(GoogleAccessTokenCheck::Accepted)
    });
    let offline = recover(&state, &authorizer, &mut |_: &str| {
        Err("offline".to_string())
    });

    assert_eq!(accepted, NativeDriveTokenRecovery::TokenAccepted);
    assert_eq!(offline, NativeDriveTokenRecovery::CheckFailed);
    assert!(authorizer.cleared_tokens().is_empty());
    assert_eq!(authorizer.silent_calls(), silent_calls_before);
    assert_eq!(cached_access_token(&state).as_deref(), Some("live-token"));
}

#[test]
fn no_cached_token_or_a_disconnected_provider_is_not_checked() {
    let authorizer = FakeAuthorizer::silently(Ok("unused"));
    let mut must_not_check =
        |_: &str| -> Result<GoogleAccessTokenCheck, String> { panic!("nothing should be checked") };

    let nothing_cached = recover(&AppState::new(), &authorizer, &mut must_not_check);
    let disconnected = recover_rejected_native_google_drive_token_with(
        &state_with_cached_token(&authorizer, "cached-token"),
        &authorizer,
        false,
        &mut must_not_check,
        SystemTime::now(),
    );

    assert_eq!(nothing_cached, NativeDriveTokenRecovery::NothingToCheck);
    assert_eq!(disconnected, NativeDriveTokenRecovery::NothingToCheck);
}

#[test]
fn reconnect_during_the_check_keeps_its_token_and_is_not_flagged() {
    let authorizer = FakeAuthorizer::silently(Ok("unused"));
    let state = state_with_cached_token(&authorizer, "revoked-token");
    authorizer.set_silent_response(Err(NativeDriveAuthorizationError::ConsentRequired));
    let reconnected_credentials =
        native_credentials_for_access_token("reconnected-token".to_string(), SystemTime::now())
            .unwrap();

    let outcome = recover(&state, &authorizer, &mut |_: &str| {
        // What a connect does to the cache while the check is on the network.
        let generation = bump_grant_generation(&state, "google_drive");
        cache_sync_credentials_if_grant_generation_is(
            &state,
            "google_drive",
            generation,
            &reconnected_credentials,
        );
        Ok(GoogleAccessTokenCheck::Rejected)
    });

    assert_eq!(outcome, NativeDriveTokenRecovery::ConsentRequired);
    assert_eq!(
        cached_access_token(&state).as_deref(),
        Some("reconnected-token")
    );
    assert!(!recorded_needs_reconnect(&state));
}
