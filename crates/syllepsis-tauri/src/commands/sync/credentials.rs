//! Cloud credentials: vault reads/writes, access-token refresh, and the process cache.

use super::*;
use crate::secrets_redacted_debug::{redacted_secret, REDACTED_SECRET_PLACEHOLDER};

/// Persist freshly minted sync tokens into the shared secrets vault under the serializing lock.
/// The write also refreshes the process cache, so the connect flow's follow-up reads never prompt.
pub(super) fn write_sync_tokens_locked(
    state: &AppState,
    provider: &str,
    tokens: SyncTokens,
) -> Result<(), String> {
    let mut store = KeyringVaultStore::new();
    let mut vault = state.secrets_vault_cache.lock().unwrap();
    vault.write_sync_tokens(&mut store, provider, tokens)
}

// Debug is hand-written below so tokens and the client secret never reach a log line.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct CloudCredentials {
    pub(super) client_id: String,
    pub(super) client_secret: Option<String>,
    pub(super) access_token: Option<String>,
    pub(super) access_token_expires_at: Option<SystemTime>,
    pub(super) refresh_token: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct CloudAccessToken {
    pub(super) token: String,
    pub(super) expires_at: Option<SystemTime>,
    /// Set when the provider issued a new refresh token alongside the access token.
    pub(super) rotated_refresh_token: Option<String>,
}

/// Why credentials could not be produced. Converts into the `String` errors the sync commands
/// return, so `?` keeps working; callers that care (cloud delete) match on the variant instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum CloudCredentialsError {
    /// No tokens in the vault for this provider. With a connected marker this is a reset or
    /// unreadable vault, which the status reports as needs_reconnect.
    NotConnected { provider: String },
    /// The provider rejected the grant; the user must reconnect.
    AuthExpired { provider: String, detail: String },
    /// Vault read, configuration, or a transient refresh failure.
    Unavailable { detail: String },
}

impl std::fmt::Display for CloudCredentialsError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CloudCredentialsError::NotConnected { provider } => {
                write!(formatter, "{provider} is not connected")
            }
            CloudCredentialsError::AuthExpired { provider, detail } => write!(
                formatter,
                "{provider} access expired or was revoked; reconnect it in Settings ({detail})"
            ),
            CloudCredentialsError::Unavailable { detail } => formatter.write_str(detail),
        }
    }
}

impl From<String> for CloudCredentialsError {
    fn from(detail: String) -> Self {
        CloudCredentialsError::Unavailable { detail }
    }
}

impl From<CloudCredentialsError> for String {
    fn from(error: CloudCredentialsError) -> Self {
        error.to_string()
    }
}

/// Credentials for a sync pass. On Android, Google Drive comes from Play Services (see
/// `native_google_drive`) instead of vault tokens; every other provider and platform reads the vault.
pub(super) fn credentials_for(
    state: &AppState,
    provider: &str,
) -> Result<CloudCredentials, CloudCredentialsError> {
    if provider_uses_native_authorization(provider) {
        let result = native_google_drive_credentials(state);
        return record_needs_reconnect_if_grant_lost(state, provider, result);
    }
    let mut store = KeyringVaultStore::new();
    let mut refresh_access_token = refresh_google_drive_access_token;
    credentials_for_with_store_and_refresh(state, &mut store, provider, &mut refresh_access_token)
}

/// Like [`credentials_for`], with the vault store and the refresh call
/// `(client_id, client_secret, refresh_token)` injected. A dead grant or
/// missing vault tokens records the provider as needing reconnect (see `reconnect_flags`).
pub(super) fn credentials_for_with_store_and_refresh(
    state: &AppState,
    store: &mut impl VaultStore,
    provider: &str,
    refresh_access_token: &mut impl FnMut(
        &str,
        Option<&str>,
        &str,
    ) -> Result<CloudAccessToken, OAuthTokenRequestError>,
) -> Result<CloudCredentials, CloudCredentialsError> {
    let result = load_and_refresh_credentials(state, store, provider, refresh_access_token);
    record_needs_reconnect_if_grant_lost(state, provider, result)
}

pub(super) fn record_needs_reconnect_if_grant_lost(
    state: &AppState,
    provider: &str,
    result: Result<CloudCredentials, CloudCredentialsError>,
) -> Result<CloudCredentials, CloudCredentialsError> {
    if matches!(
        result,
        Err(CloudCredentialsError::AuthExpired { .. } | CloudCredentialsError::NotConnected { .. })
    ) {
        record_cloud_sync_provider_needs_reconnect(state, provider);
    }
    result
}

fn load_and_refresh_credentials(
    state: &AppState,
    store: &mut impl VaultStore,
    provider: &str,
    refresh_access_token: &mut impl FnMut(
        &str,
        Option<&str>,
        &str,
    ) -> Result<CloudAccessToken, OAuthTokenRequestError>,
) -> Result<CloudCredentials, CloudCredentialsError> {
    descriptor_for(provider)?;
    let cached = cached_sync_credentials(state, provider);
    let served_from_process_cache = cached.is_some();
    let mut credentials = match cached {
        Some(credentials) => credentials,
        None => read_credentials_from_vault(state, store, provider)?,
    };
    let grant_used = grant_identity(&credentials.refresh_token, &credentials.access_token);
    let refreshed = refresh_google_drive_access_token_if_needed(
        provider,
        &mut credentials,
        refresh_access_token,
    )
    .map_err(|error| match error {
        OAuthTokenRequestError::AuthExpired { detail } => CloudCredentialsError::AuthExpired {
            provider: provider.to_string(),
            detail,
        },
        OAuthTokenRequestError::Transient { detail } => {
            CloudCredentialsError::Unavailable { detail }
        }
    })?;
    if refreshed || !served_from_process_cache {
        if let Some(grant_used) = grant_used.as_deref() {
            store_credentials_if_grant_unchanged(
                state,
                store,
                provider,
                grant_used,
                &credentials,
                refreshed,
            );
        }
    }
    Ok(credentials)
}

/// The token that identifies a grant: the refresh token, or for an access-token-only grant the
/// access token. A refresh changes the access token but never this identity.
fn grant_identity(refresh_token: &Option<String>, access_token: &Option<String>) -> Option<String> {
    trimmed_token(refresh_token.clone()).or_else(|| trimmed_token(access_token.clone()))
}

/// Cold credential cache: read through the process-cached vault under the shared lock, then
/// release it before any refresh network call. Only the first vault access of the session reaches
/// the OS keychain.
fn read_credentials_from_vault(
    state: &AppState,
    store: &mut impl VaultStore,
    provider: &str,
) -> Result<CloudCredentials, CloudCredentialsError> {
    let tokens = {
        let mut vault = state.secrets_vault_cache.lock().unwrap();
        vault.read_sync_tokens(store, provider)?.unwrap_or_default()
    };
    let access_token = trimmed_token(tokens.access_token);
    let refresh_token = trimmed_token(tokens.refresh_token);
    if access_token.is_none() && refresh_token.is_none() {
        return Err(CloudCredentialsError::NotConnected {
            provider: provider.to_string(),
        });
    }
    let access_token_expires_at = tokens
        .access_token_expires_at_unix_seconds
        .and_then(|seconds| SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds)));
    Ok(cloud_credentials_for_tokens(
        provider,
        access_token,
        access_token_expires_at,
        refresh_token,
    )?)
}

/// Cache the credentials (and, after a refresh, write them back to the vault so a restart reuses
/// the access token and a rotated refresh token is not lost with the process).
///
/// Read-check-write under one hold of the vault lock: the vault read or refresh ran without the
/// lock, and if a disconnect or reconnect happened meanwhile, writing would resurrect deleted
/// tokens or overwrite the new grant, in the vault or in the process cache (which delete and sync
/// treat as "connected"). A failed keychain write is logged, not returned: the in-process
/// credentials are valid, and failing the sync pass over a cache write would hide working sync.
fn store_credentials_if_grant_unchanged(
    state: &AppState,
    store: &mut impl VaultStore,
    provider: &str,
    grant_used: &str,
    credentials: &CloudCredentials,
    write_back_to_vault: bool,
) {
    let mut vault = state.secrets_vault_cache.lock().unwrap();
    let grant_is_unchanged = match vault.read_sync_tokens(store, provider) {
        Ok(Some(stored)) => {
            grant_identity(&stored.refresh_token, &stored.access_token).as_deref()
                == Some(grant_used)
        }
        Ok(None) => false,
        Err(error) => {
            tracing::warn!(%provider, %error, "skipped storing sync credentials");
            false
        }
    };
    if !grant_is_unchanged {
        return;
    }
    if write_back_to_vault {
        if let Err(error) =
            vault.write_sync_tokens(store, provider, sync_tokens_for_credentials(credentials))
        {
            tracing::warn!(%provider, %error, "could not persist refreshed sync tokens");
        }
    }
    cache_sync_credentials(state, provider, credentials);
}

/// The vault form of `credentials`.
pub(super) fn sync_tokens_for_credentials(credentials: &CloudCredentials) -> SyncTokens {
    SyncTokens {
        access_token: credentials.access_token.clone(),
        refresh_token: credentials.refresh_token.clone(),
        access_token_expires_at_unix_seconds: credentials
            .access_token_expires_at
            .and_then(|expires_at| expires_at.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|since_epoch| since_epoch.as_secs()),
    }
}

/// Returns whether a refresh happened (so the caller persists the new token).
fn refresh_google_drive_access_token_if_needed(
    provider: &str,
    credentials: &mut CloudCredentials,
    refresh_access_token: &mut impl FnMut(
        &str,
        Option<&str>,
        &str,
    ) -> Result<CloudAccessToken, OAuthTokenRequestError>,
) -> Result<bool, OAuthTokenRequestError> {
    if provider != "google_drive" || google_drive_access_token_is_current(credentials) {
        return Ok(false);
    }
    let Some(refresh_token) = credentials.refresh_token.as_deref() else {
        return Ok(false);
    };
    let access_token = refresh_access_token(
        &credentials.client_id,
        credentials.client_secret.as_deref(),
        refresh_token,
    )?;
    credentials.access_token = Some(access_token.token);
    credentials.access_token_expires_at = access_token.expires_at;
    if let Some(rotated_refresh_token) = access_token.rotated_refresh_token {
        credentials.refresh_token = Some(rotated_refresh_token);
    }
    Ok(true)
}

fn google_drive_access_token_is_current(credentials: &CloudCredentials) -> bool {
    if credentials.access_token.is_none() {
        return false;
    }
    let Some(expires_at) = credentials.access_token_expires_at else {
        return credentials.refresh_token.is_none();
    };
    expires_at
        .duration_since(SystemTime::now())
        .map(|remaining| remaining > ACCESS_TOKEN_REFRESH_SAFETY_WINDOW)
        .unwrap_or(false)
}

pub(super) fn cloud_credentials_for_tokens(
    provider: &str,
    access_token: Option<String>,
    access_token_expires_at: Option<SystemTime>,
    refresh_token: Option<String>,
) -> Result<CloudCredentials, String> {
    let oauth_client_config = oauth_client_config(provider)?;
    Ok(CloudCredentials {
        client_id: oauth_client_config.client_id.trim().to_string(),
        client_secret: oauth_client_config
            .client_secret
            .map(|secret| secret.trim().to_string())
            .filter(|secret| !secret.is_empty()),
        access_token,
        access_token_expires_at,
        refresh_token,
    })
}

pub(super) fn cached_sync_credentials(
    state: &AppState,
    provider: &str,
) -> Option<CloudCredentials> {
    let cache = state.cloud_sync_credentials.lock().unwrap();
    let credentials = cache.get(provider)?;
    Some(CloudCredentials {
        client_id: credentials.client_id.clone(),
        client_secret: credentials.client_secret.clone(),
        access_token: credentials.access_token.clone(),
        access_token_expires_at: credentials.access_token_expires_at,
        refresh_token: credentials.refresh_token.clone(),
    })
}

pub(super) fn cache_sync_credentials(
    state: &AppState,
    provider: &str,
    credentials: &CloudCredentials,
) {
    state.cloud_sync_credentials.lock().unwrap().insert(
        provider.to_string(),
        CachedCloudSyncCredentials {
            client_id: credentials.client_id.clone(),
            client_secret: credentials.client_secret.clone(),
            access_token: credentials.access_token.clone(),
            access_token_expires_at: credentials.access_token_expires_at,
            refresh_token: credentials.refresh_token.clone(),
        },
    );
}

pub(super) fn remove_cached_sync_credentials(state: &AppState, provider: &str) {
    state
        .cloud_sync_credentials
        .lock()
        .unwrap()
        .remove(provider);
}

impl std::fmt::Debug for CloudCredentials {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // client_id is public (it ships in the app), so it stays readable.
        formatter
            .debug_struct("CloudCredentials")
            .field("client_id", &self.client_id)
            .field("client_secret", &redacted_secret(&self.client_secret))
            .field("access_token", &redacted_secret(&self.access_token))
            .field("access_token_expires_at", &self.access_token_expires_at)
            .field("refresh_token", &redacted_secret(&self.refresh_token))
            .finish()
    }
}

impl std::fmt::Debug for CloudAccessToken {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CloudAccessToken")
            .field("token", &REDACTED_SECRET_PLACEHOLDER)
            .field("expires_at", &self.expires_at)
            .field(
                "rotated_refresh_token",
                &redacted_secret(&self.rotated_refresh_token),
            )
            .finish()
    }
}

fn trimmed_token(token: Option<String>) -> Option<String> {
    token
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIENT_SECRET_VALUE: &str = "client-secret-value-must-not-leak";
    const ACCESS_TOKEN_VALUE: &str = "access-token-value-must-not-leak";
    const REFRESH_TOKEN_VALUE: &str = "refresh-token-value-must-not-leak";

    #[test]
    fn cloud_credentials_debug_redacts_tokens_and_client_secret() {
        let credentials = CloudCredentials {
            client_id: "public-client-id".to_string(),
            client_secret: Some(CLIENT_SECRET_VALUE.to_string()),
            access_token: Some(ACCESS_TOKEN_VALUE.to_string()),
            access_token_expires_at: None,
            refresh_token: Some(REFRESH_TOKEN_VALUE.to_string()),
        };
        let access_token = CloudAccessToken {
            token: ACCESS_TOKEN_VALUE.to_string(),
            expires_at: None,
            rotated_refresh_token: Some(REFRESH_TOKEN_VALUE.to_string()),
        };

        let debug_output = format!("{credentials:?} {access_token:?}");

        for secret in [CLIENT_SECRET_VALUE, ACCESS_TOKEN_VALUE, REFRESH_TOKEN_VALUE] {
            assert!(
                !debug_output.contains(secret),
                "{secret} leaked: {debug_output}"
            );
        }
        assert!(debug_output.contains("public-client-id"));
        assert!(debug_output.contains(REDACTED_SECRET_PLACEHOLDER));
    }
}
