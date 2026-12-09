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
}

pub(super) fn credentials_for(
    state: &AppState,
    provider: &str,
) -> Result<CloudCredentials, String> {
    let mut store = KeyringVaultStore::new();
    let mut refresh_access_token = refresh_google_drive_access_token;
    credentials_for_with_store_and_refresh(state, &mut store, provider, &mut refresh_access_token)
}

pub(super) fn credentials_for_with_store_and_refresh(
    state: &AppState,
    store: &mut impl VaultStore,
    provider: &str,
    refresh_access_token: &mut impl FnMut(&str, Option<&str>, &str) -> Result<CloudAccessToken, String>,
) -> Result<CloudCredentials, String> {
    descriptor_for(provider)?;
    if let Some(mut credentials) = cached_sync_credentials(state, provider) {
        refresh_google_drive_access_token_if_needed(
            provider,
            &mut credentials,
            refresh_access_token,
        )?;
        cache_sync_credentials(state, provider, &credentials);
        return Ok(credentials);
    }
    // Cold credential cache: read through the process-cached vault under the shared lock, then
    // release it before any refresh network call. Only the first vault access of the session
    // reaches the OS keychain.
    let tokens = {
        let mut vault = state.secrets_vault_cache.lock().unwrap();
        vault.read_sync_tokens(store, provider)?.unwrap_or_default()
    };
    let access_token = trimmed_token(tokens.access_token);
    let refresh_token = trimmed_token(tokens.refresh_token);
    let oauth_client_config = oauth_client_config(provider)?;
    let mut credentials = CloudCredentials {
        client_id: oauth_client_config.client_id.trim().to_string(),
        client_secret: oauth_client_config
            .client_secret
            .map(|secret| secret.trim().to_string())
            .filter(|secret| !secret.is_empty()),
        access_token,
        access_token_expires_at: None,
        refresh_token,
    };
    if credentials.access_token.is_none() && credentials.refresh_token.is_none() {
        return Err(format!("{provider} is not connected"));
    }
    refresh_google_drive_access_token_if_needed(provider, &mut credentials, refresh_access_token)?;
    cache_sync_credentials(state, provider, &credentials);
    Ok(credentials)
}

fn refresh_google_drive_access_token_if_needed(
    provider: &str,
    credentials: &mut CloudCredentials,
    refresh_access_token: &mut impl FnMut(&str, Option<&str>, &str) -> Result<CloudAccessToken, String>,
) -> Result<(), String> {
    if provider != "google_drive" || google_drive_access_token_is_current(credentials) {
        return Ok(());
    }
    let Some(refresh_token) = credentials.refresh_token.as_deref() else {
        return Ok(());
    };
    let access_token = refresh_access_token(
        &credentials.client_id,
        credentials.client_secret.as_deref(),
        refresh_token,
    )?;
    credentials.access_token = Some(access_token.token);
    credentials.access_token_expires_at = access_token.expires_at;
    Ok(())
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
