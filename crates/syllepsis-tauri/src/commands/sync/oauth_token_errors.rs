//! Typed failures of OAuth token-endpoint requests (code exchange and refresh).
//!
//! The split matters because the two need opposite handling: a dead grant never recovers by
//! retrying, so the UI must ask the user to reconnect; anything else may succeed on the next pass,
//! and flagging it as "reconnect" would send users through consent for a flaky network.

use std::fmt;

/// OAuth `error` code for a grant (refresh token or authorization code) that is expired, revoked,
/// or otherwise unusable (RFC 6749 section 5.2).
const OAUTH_INVALID_GRANT_ERROR_CODE: &str = "invalid_grant";
const HTTP_STATUS_BAD_REQUEST: u16 = 400;
const HTTP_STATUS_UNAUTHORIZED: u16 = 401;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum OAuthTokenRequestError {
    /// The grant is dead (revoked at the provider, expired, password change): only a fresh connect
    /// fixes it.
    AuthExpired { detail: String },
    /// Everything else: network failure, timeout, 5xx, a malformed response, or a configuration
    /// problem. Reconnecting is not known to help, so the provider stays "connected".
    Transient { detail: String },
}

impl OAuthTokenRequestError {
    pub(super) fn transient(detail: impl Into<String>) -> Self {
        OAuthTokenRequestError::Transient {
            detail: detail.into(),
        }
    }
}

impl fmt::Display for OAuthTokenRequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OAuthTokenRequestError::AuthExpired { detail } => {
                write!(formatter, "authorization expired or was revoked: {detail}")
            }
            OAuthTokenRequestError::Transient { detail } => formatter.write_str(detail),
        }
    }
}

impl From<OAuthTokenRequestError> for String {
    fn from(error: OAuthTokenRequestError) -> Self {
        error.to_string()
    }
}

/// Classify a non-success token-endpoint response. Pure, so it is testable without a network.
///
/// Only `invalid_grant` (on 400 or 401) is a dead grant, for a refresh as for a code exchange. A 401
/// with any other or no error code is typically `invalid_client` (a rejected or rotated client
/// secret): a reconnect runs into the same client error, so flagging needs_reconnect would only
/// send the user through consent for nothing.
pub(super) fn classify_oauth_token_http_failure(
    http_status: u16,
    response_body: &str,
    detail: String,
) -> OAuthTokenRequestError {
    let status_can_signal_dead_grant =
        http_status == HTTP_STATUS_BAD_REQUEST || http_status == HTTP_STATUS_UNAUTHORIZED;
    let response_names_invalid_grant = serde_json::from_str::<serde_json::Value>(response_body)
        .ok()
        .and_then(|json| json.get("error")?.as_str().map(str::to_string))
        .is_some_and(|error_code| error_code == OAUTH_INVALID_GRANT_ERROR_CODE);
    if status_can_signal_dead_grant && response_names_invalid_grant {
        OAuthTokenRequestError::AuthExpired { detail }
    } else {
        OAuthTokenRequestError::Transient { detail }
    }
}
