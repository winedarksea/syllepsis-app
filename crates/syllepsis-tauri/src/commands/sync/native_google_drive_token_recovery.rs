//! Recovering from a Play Services token that Google has stopped accepting.
//!
//! Play Services caches the access token and keeps returning it after the user removes access in
//! their Google account, so every pass would fail with a generic error while the status stays
//! Connected. OpenDAL's gdrive backend maps a 401 to `ErrorKind::Unexpected`, so the failure
//! itself cannot tell a rejected token from any other error. Instead, after a failed cloud
//! operation the cached token is checked against Google's tokeninfo endpoint, which answers
//! 400 for an invalid, expired or revoked token. A rejected token is cleared from Play Services
//! and from this process, then one silent authorize decides: a new token is cached for the next
//! pass; `ConsentRequired` records needs_reconnect, as `credentials_for` does.

use super::*;

/// Token introspection; 200 for a live token, 400 for one Google no longer accepts.
pub(super) const GOOGLE_TOKENINFO_URL: &str = "https://oauth2.googleapis.com/tokeninfo";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GoogleAccessTokenCheck {
    Accepted,
    Rejected,
}

/// What a recovery attempt found and did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NativeDriveTokenRecovery {
    /// Disconnected, or no token cached in this process: nothing was used, so nothing to check.
    NothingToCheck,
    /// Google accepts the token: the failure was something else; nothing changed.
    TokenAccepted,
    /// Google could not be asked (offline, server error); nothing changed.
    CheckFailed,
    /// The rejected token was cleared and a fresh one is cached for the next pass.
    TokenReplaced,
    /// The grant is gone; the provider is recorded as needing reconnect.
    ConsentRequired,
    /// The rejected token was cleared but the silent authorize failed transiently; the next
    /// `credentials_for` asks Play Services again.
    ReauthorizeFailed,
}

/// Production check. POST, not GET: the token goes in the body, never into a URL that an error
/// message or a proxy could log.
pub(super) fn check_google_access_token(
    access_token: &str,
) -> Result<GoogleAccessTokenCheck, String> {
    let response = oauth_token_http_client()?
        .post(GOOGLE_TOKENINFO_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(format!("access_token={}", percent_encode(access_token)))
        .send()
        .map_err(|error| format!("Google token check failed: {error}"))?;
    match response.status() {
        status if status.is_success() => Ok(GoogleAccessTokenCheck::Accepted),
        reqwest::StatusCode::BAD_REQUEST => Ok(GoogleAccessTokenCheck::Rejected),
        status => Err(format!("Google token check returned {status}")),
    }
}

/// Call after any failed cloud operation for `provider`, on a worker (it blocks on the network
/// and on Play Services). A no-op for providers that are not platform-authorized on this build.
pub(super) fn recover_native_google_drive_token_after_failed_operation(
    state: &AppState,
    provider: &str,
) {
    if !provider_uses_native_authorization(provider) {
        return;
    }
    let installation = match installed_native_google_drive() {
        Ok(installation) => installation,
        Err(error) => {
            tracing::warn!(%error, "Google Drive token check skipped");
            return;
        }
    };
    let provider_is_marked_connected =
        match load_cloud_sync_connection_markers_from_path(&installation.connection_markers_path) {
            Ok(markers) => markers.contains(provider),
            Err(error) => {
                tracing::warn!(%error, "Google Drive token check skipped");
                return;
            }
        };
    let outcome = recover_rejected_native_google_drive_token_with(
        state,
        installation.authorizer.as_ref(),
        provider_is_marked_connected,
        &mut check_google_access_token,
        SystemTime::now(),
    );
    tracing::info!(
        ?outcome,
        "Google Drive token check after a failed operation"
    );
}

/// Passes `result` through, checking the native Drive token first when it is a failure.
pub(super) fn checking_native_drive_token_on_failure<T>(
    state: &AppState,
    provider: &str,
    result: Result<T, String>,
) -> Result<T, String> {
    if result.is_err() {
        recover_native_google_drive_token_after_failed_operation(state, provider);
    }
    result
}

/// [`recover_native_google_drive_token_after_failed_operation`] with the authorizer, connection
/// marker and network check injected. Never logs the token.
pub(super) fn recover_rejected_native_google_drive_token_with(
    state: &AppState,
    authorizer: &dyn NativeGoogleDriveAuthorizer,
    provider_is_marked_connected: bool,
    check_access_token: &mut impl FnMut(&str) -> Result<GoogleAccessTokenCheck, String>,
    now: SystemTime,
) -> NativeDriveTokenRecovery {
    let provider = NATIVE_GOOGLE_DRIVE_PROVIDER;
    if !provider_is_marked_connected {
        return NativeDriveTokenRecovery::NothingToCheck;
    }
    let generation_at_check_start = current_grant_generation(state, provider);
    let Some(used_access_token) =
        cached_sync_credentials(state, provider).and_then(|credentials| credentials.access_token)
    else {
        return NativeDriveTokenRecovery::NothingToCheck;
    };
    match check_access_token(&used_access_token) {
        Ok(GoogleAccessTokenCheck::Accepted) => return NativeDriveTokenRecovery::TokenAccepted,
        Ok(GoogleAccessTokenCheck::Rejected) => {}
        Err(error) => {
            tracing::warn!(%error, "could not check the Google Drive token");
            return NativeDriveTokenRecovery::CheckFailed;
        }
    }
    tracing::warn!("Google rejected the cached Google Drive token; clearing it");
    if let Err(error) = authorizer.clear_token(&used_access_token) {
        tracing::warn!(%error, "could not clear the rejected Google Drive token");
    }
    remove_cached_access_token_if_grant_generation_is(
        state,
        provider,
        generation_at_check_start,
        &used_access_token,
    );
    match authorizer.authorize(false) {
        Ok(access_token) if access_token == used_access_token => {
            tracing::warn!("Google Play services returned the rejected token again");
            NativeDriveTokenRecovery::ReauthorizeFailed
        }
        Ok(access_token) => match native_credentials_for_access_token(access_token, now) {
            Ok(credentials) => {
                cache_sync_credentials_if_grant_generation_is(
                    state,
                    provider,
                    generation_at_check_start,
                    &credentials,
                );
                NativeDriveTokenRecovery::TokenReplaced
            }
            Err(error) => {
                tracing::warn!(%error, "could not use the new Google Drive token");
                NativeDriveTokenRecovery::ReauthorizeFailed
            }
        },
        Err(NativeDriveAuthorizationError::ConsentRequired) => {
            // A reconnect during the check owns the grant now; its state must not be flagged.
            if current_grant_generation(state, provider) == generation_at_check_start {
                record_cloud_sync_provider_needs_reconnect(state, provider);
            }
            NativeDriveTokenRecovery::ConsentRequired
        }
        Err(NativeDriveAuthorizationError::Failed(error)) => {
            tracing::warn!(%error, "re-authorizing Google Drive after a rejected token failed");
            NativeDriveTokenRecovery::ReauthorizeFailed
        }
    }
}
