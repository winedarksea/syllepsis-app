//! Revoking a provider's grant on disconnect, so "Disconnect" also removes Syllepsis's access at
//! the provider instead of only forgetting the tokens locally.

use super::*;
use crate::secrets_redacted_debug::redacted_secret;

/// RFC 7009 revocation; accepts an access or a refresh token as form field `token`. Desktop
/// revokes the refresh token, which also kills its access tokens. Android has only Play Services'
/// access token; revoking it removes the whole drive.file grant (verified on device, see
/// docs/android.md WU0), after which `native_google_drive` clears Play Services' cached copy.
pub(super) const GOOGLE_OAUTH_REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";
/// Revokes the bearer access token (and, for an offline grant, its refresh token with it).
const DROPBOX_TOKEN_REVOKE_URL: &str = "https://api.dropboxapi.com/2/auth/token/revoke";

const GOOGLE_PERMISSIONS_PAGE: &str = "myaccount.google.com/permissions";
const DROPBOX_CONNECTED_APPS_PAGE: &str = "www.dropbox.com/account/connected_apps";
const MICROSOFT_APP_PERMISSIONS_PAGE: &str = "account.live.com/consent/Manage";

/// What the disconnect found to revoke, captured before the local tokens are deleted.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct RevocableTokens {
    pub(super) access_token: Option<String>,
    pub(super) refresh_token: Option<String>,
}

impl std::fmt::Debug for RevocableTokens {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RevocableTokens")
            .field("access_token", &redacted_secret(&self.access_token))
            .field("refresh_token", &redacted_secret(&self.refresh_token))
            .finish()
    }
}

impl RevocableTokens {
    pub(super) fn is_empty(&self) -> bool {
        self.access_token.is_none() && self.refresh_token.is_none()
    }
}

/// Revoke a Google OAuth token (access or refresh). Shared by desktop (`revoke_provider_grant`) and
/// Android (`revoke_native_google_drive_grant_with`).
pub(super) fn revoke_google_oauth_token(token: &str) -> Result<(), String> {
    let response = oauth_token_http_client()?
        .post(GOOGLE_OAUTH_REVOKE_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(format!("token={}", percent_encode(token)))
        .send()
        .map_err(|error| format!("Google revoke request failed: {error}"))?;
    let status = response.status();
    if status.is_success() {
        return Ok(());
    }
    Err(format!(
        "Google revoke returned {status}: {}",
        response.text().unwrap_or_default()
    ))
}

pub(super) fn revoke_dropbox_access_token(access_token: &str) -> Result<(), String> {
    let response = oauth_token_http_client()?
        .post(DROPBOX_TOKEN_REVOKE_URL)
        .bearer_auth(access_token)
        .send()
        .map_err(|error| format!("Dropbox revoke request failed: {error}"))?;
    let status = response.status();
    if status.is_success() {
        return Ok(());
    }
    Err(format!(
        "Dropbox revoke returned {status}: {}",
        response.text().unwrap_or_default()
    ))
}

/// Production revoke dispatch, injected into the disconnect so tests can stand in for the network.
pub(super) fn revoke_provider_grant(
    provider: &str,
    tokens: &RevocableTokens,
) -> Result<(), String> {
    match provider {
        "google_drive" => {
            let token = tokens
                .refresh_token
                .as_deref()
                .or(tokens.access_token.as_deref())
                .ok_or_else(|| "no Google token to revoke".to_string())?;
            revoke_google_oauth_token(token)
        }
        "dropbox" => {
            let access_token = tokens
                .access_token
                .as_deref()
                .ok_or_else(|| "no Dropbox access token to revoke".to_string())?;
            revoke_dropbox_access_token(access_token)
        }
        _ => Err("Syllepsis cannot revoke this provider's access automatically".to_string()),
    }
}

/// The user-facing message for a failed revoke: names where to remove access by hand.
pub(super) fn revoke_failure_message(provider: &str, error: &str) -> String {
    let permissions_page = match provider {
        "google_drive" => GOOGLE_PERMISSIONS_PAGE,
        "dropbox" => DROPBOX_CONNECTED_APPS_PAGE,
        _ => MICROSOFT_APP_PERMISSIONS_PAGE,
    };
    format!("Couldn't revoke access; remove it at {permissions_page} ({error})")
}
