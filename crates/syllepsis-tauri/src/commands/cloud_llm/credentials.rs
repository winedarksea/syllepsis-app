//! Cloud LLM credentials: keychain vault access plus the per-provider in-memory caches.
//!
//! Invariant: the credential cache only ever mirrors what is *saved* in the vault. A connection
//! test with draft values reads through it but never writes to it, otherwise an unsaved base URL
//! would silently receive the stored key and later note text.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use crate::secrets::{CachedSecretsVault, LlmSecret, VaultStore};
use crate::state::{AppState, CachedCloudLlmCredentials, CachedCloudLlmModels};

use super::config::MODEL_CACHE_TTL;
use super::endpoint_policy::validate_openai_compatible_base_url;
use super::{descriptor_for, CloudLlmModel, CloudLlmProviderSettings};

/// Owned handles to the shared state cloud LLM calls need, so the work can move onto a blocking
/// thread without borrowing the (non-`Clone`) [`AppState`].
#[derive(Clone)]
pub(crate) struct CloudLlmStateHandles {
    pub(super) vault: Arc<Mutex<CachedSecretsVault>>,
    pub(super) credentials: Arc<Mutex<HashMap<String, CachedCloudLlmCredentials>>>,
    pub(super) models: Arc<Mutex<HashMap<String, CachedCloudLlmModels>>>,
}

impl CloudLlmStateHandles {
    pub(crate) fn from_app_state(state: &AppState) -> Self {
        CloudLlmStateHandles {
            vault: state.secrets_vault_cache.clone(),
            credentials: state.cloud_llm_credentials.clone(),
            models: state.cloud_llm_models.clone(),
        }
    }
}

// Debug is hand-written below so the API key never reaches a log line.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct CloudLlmCredentials {
    pub(super) api_key: Option<String>,
    pub(super) base_url: Option<String>,
}

impl std::fmt::Debug for CloudLlmCredentials {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::secrets_redacted_debug::redacted_secret;
        formatter
            .debug_struct("CloudLlmCredentials")
            .field("api_key", &redacted_secret(&self.api_key))
            .field("base_url", &redacted_secret(&self.base_url))
            .finish()
    }
}

impl CloudLlmCredentials {
    fn from_secret(secret: LlmSecret) -> Self {
        CloudLlmCredentials {
            api_key: trimmed_secret(secret.api_key),
            base_url: trimmed_secret(secret.base_url),
        }
    }
}

/// Merge `settings` into the stored secret and persist it. Returns the secret as saved.
pub(super) fn save_settings(
    vault: &mut CachedSecretsVault,
    store: &mut impl VaultStore,
    settings: CloudLlmProviderSettings,
) -> Result<LlmSecret, String> {
    descriptor_for(&settings.provider)?;
    // Saving is the user's retry after allowing keychain access, so it must reach the keychain.
    vault.forget_cached_load_failure();
    let mut secret = vault
        .read_llm_secret(store, &settings.provider)?
        .unwrap_or_default();
    apply_optional_field(&mut secret.api_key, settings.api_key);
    apply_optional_field(&mut secret.base_url, settings.base_url);
    if settings.provider == "openai_compatible" {
        if let Some(base_url) = &secret.base_url {
            validate_openai_compatible_base_url(base_url)?;
        }
    }
    vault.write_llm_secret(store, &settings.provider, secret.clone())?;
    Ok(secret)
}

/// Save settings and replace the provider's cached credentials with the full saved secret.
///
/// The cache entry is rebuilt from the vault document (both fields), never patched with only the
/// edited field: patching a cold entry left the untouched field `None`, which `credentials_for`
/// then trusted over the vault (401s or "not configured" until restart). The model list is
/// dropped because it belonged to the previous host/key.
pub(super) fn save_settings_and_refresh_caches(
    handles: &CloudLlmStateHandles,
    store: &mut impl VaultStore,
    settings: CloudLlmProviderSettings,
) -> Result<(), String> {
    let provider = settings.provider.clone();
    // Lock order everywhere: vault, then credentials cache.
    let mut vault = handles.vault.lock().unwrap();
    let saved_secret = save_settings(&mut vault, store, settings)?;
    cache_credentials(
        handles,
        &provider,
        &CloudLlmCredentials::from_secret(saved_secret),
    );
    drop(vault);
    handles.models.lock().unwrap().remove(&provider);
    Ok(())
}

pub(super) fn clear_settings(
    vault: &mut CachedSecretsVault,
    store: &mut impl VaultStore,
    provider: &str,
) -> Result<(), String> {
    descriptor_for(provider)?;
    vault.delete_llm_secret(store, provider)
}

pub(super) fn clear_settings_and_caches(
    handles: &CloudLlmStateHandles,
    store: &mut impl VaultStore,
    provider: &str,
) -> Result<(), String> {
    {
        let mut vault = handles.vault.lock().unwrap();
        clear_settings(&mut vault, store, provider)?;
    }
    handles.credentials.lock().unwrap().remove(provider);
    handles.models.lock().unwrap().remove(provider);
    Ok(())
}

/// Apply an optional settings field to a stored secret: `None` leaves it untouched, an empty string
/// clears it, and any other value replaces it (trimmed).
fn apply_optional_field(field: &mut Option<String>, update: Option<String>) {
    match update {
        None => {}
        Some(value) if value.trim().is_empty() => *field = None,
        Some(value) => *field = Some(value.trim().to_string()),
    }
}

/// Saved credentials for `provider`, from the cache or (cold cache) the process-cached vault.
pub(super) fn credentials_for(
    handles: &CloudLlmStateHandles,
    store: &mut impl VaultStore,
    provider: &str,
) -> Result<CloudLlmCredentials, String> {
    descriptor_for(provider)?;
    if let Some(credentials) = cached_credentials(handles, provider) {
        return Ok(credentials);
    }
    // Only the first vault access of the session reaches the OS keychain. The cache is filled while
    // the vault lock is held so a concurrent save cannot be overwritten with the older secret.
    let mut vault = handles.vault.lock().unwrap();
    let secret = vault.read_llm_secret(store, provider)?.unwrap_or_default();
    let credentials = CloudLlmCredentials::from_secret(secret);
    cache_credentials(handles, provider, &credentials);
    drop(vault);
    Ok(credentials)
}

pub(super) fn provider_is_configured(
    handles: &CloudLlmStateHandles,
    store: &mut impl VaultStore,
    provider: &str,
) -> Result<bool, String> {
    let credentials = credentials_for(handles, store, provider)?;
    match provider {
        "anthropic" => Ok(credentials.api_key.is_some()),
        "openai_compatible" => Ok(credentials.base_url.is_some()),
        provider => Err(format!("unknown cloud LLM provider: {provider}")),
    }
}

/// Saved credentials with any typed-but-unsaved draft fields layered on top, for a connection
/// test. Reads the cache and vault; writes neither.
pub(super) fn credentials_with_draft_overrides(
    handles: &CloudLlmStateHandles,
    store: &mut impl VaultStore,
    settings: &CloudLlmProviderSettings,
) -> Result<CloudLlmCredentials, String> {
    let needs_saved_values = settings.api_key.is_none() || settings.base_url.is_none();
    let saved = if needs_saved_values {
        let mut vault = handles.vault.lock().unwrap();
        // A connection test is an explicit user action, so it retries a denied keychain read.
        vault.forget_cached_load_failure();
        let secret = vault
            .read_llm_secret(store, &settings.provider)?
            .unwrap_or_default();
        CloudLlmCredentials::from_secret(secret)
    } else {
        descriptor_for(&settings.provider)?;
        CloudLlmCredentials {
            api_key: None,
            base_url: None,
        }
    };
    Ok(CloudLlmCredentials {
        api_key: match &settings.api_key {
            Some(draft) => trimmed_secret(Some(draft.clone())),
            None => saved.api_key,
        },
        base_url: match &settings.base_url {
            Some(draft) => trimmed_secret(Some(draft.clone())),
            None => saved.base_url,
        },
    })
}

/// True when a connection test used only saved values, so its model list describes the saved
/// configuration and may be cached.
pub(super) fn settings_have_no_draft_overrides(settings: &CloudLlmProviderSettings) -> bool {
    settings.api_key.is_none() && settings.base_url.is_none()
}

pub(super) fn cached_credentials(
    handles: &CloudLlmStateHandles,
    provider: &str,
) -> Option<CloudLlmCredentials> {
    let cache = handles.credentials.lock().unwrap();
    let credentials = cache.get(provider)?;
    Some(CloudLlmCredentials {
        api_key: credentials.api_key.clone(),
        base_url: credentials.base_url.clone(),
    })
}

fn cache_credentials(
    handles: &CloudLlmStateHandles,
    provider: &str,
    credentials: &CloudLlmCredentials,
) {
    handles.credentials.lock().unwrap().insert(
        provider.to_string(),
        CachedCloudLlmCredentials {
            api_key: credentials.api_key.clone(),
            base_url: credentials.base_url.clone(),
        },
    );
}

pub(super) fn cache_cloud_models(
    handles: &CloudLlmStateHandles,
    provider: &str,
    models: &[CloudLlmModel],
) {
    handles.models.lock().unwrap().insert(
        provider.to_string(),
        CachedCloudLlmModels {
            model_ids: models.iter().map(|model| model.id.clone()).collect(),
            fetched_at: SystemTime::now(),
        },
    );
}

pub(super) fn cached_cloud_models(
    handles: &CloudLlmStateHandles,
    provider: &str,
) -> Option<Vec<CloudLlmModel>> {
    let cache = handles.models.lock().unwrap();
    let entry = cache.get(provider)?;
    if entry.fetched_at.elapsed().ok()? > MODEL_CACHE_TTL {
        return None;
    }
    Some(
        entry
            .model_ids
            .iter()
            .map(|id| CloudLlmModel { id: id.clone() })
            .collect(),
    )
}

pub(super) fn trimmed_secret(secret: Option<String>) -> Option<String> {
    secret
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
