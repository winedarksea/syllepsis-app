//! OAuth client id/secret configuration: bundled ids, local overrides, env and baked secrets.

use super::*;

#[derive(Deserialize)]
pub(super) struct CloudSyncOAuthClientConfig {
    pub(super) client_id: String,
    pub(super) callback_port: u16,
    #[serde(default)]
    pub(super) client_secret: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct CloudSyncOAuthClientIds {
    pub(super) google_drive: CloudSyncOAuthClientConfig,
    pub(super) dropbox: CloudSyncOAuthClientConfig,
    pub(super) onedrive: CloudSyncOAuthClientConfig,
}

#[cfg(debug_assertions)]
#[derive(Default, Deserialize)]
struct CloudSyncOAuthClientIdOverrides {
    #[serde(default)]
    google_drive: Option<CloudSyncOAuthClientConfigOverride>,
    #[serde(default)]
    dropbox: Option<CloudSyncOAuthClientConfigOverride>,
    #[serde(default)]
    onedrive: Option<CloudSyncOAuthClientConfigOverride>,
}

#[cfg(debug_assertions)]
#[derive(Default, Deserialize)]
struct CloudSyncOAuthClientConfigOverride {
    client_id: Option<String>,
    callback_port: Option<u16>,
    client_secret: Option<String>,
}

pub(super) fn oauth_client_config(provider: &str) -> Result<CloudSyncOAuthClientConfig, String> {
    let configured_client_ids: CloudSyncOAuthClientIds =
        serde_json::from_str(include_str!("../../../oauth-client-ids.json"))
            .map_err(|error| format!("parse bundled OAuth client IDs: {error}"))?;
    let mut config = match provider {
        "google_drive" => configured_client_ids.google_drive,
        "dropbox" => configured_client_ids.dropbox,
        "onedrive" => configured_client_ids.onedrive,
        other => return Err(format!("unknown cloud sync provider: {other}")),
    };
    // Android never needs a client secret: Google Drive there is authorized by Play Services
    // (package + signing SHA-1), and the code exchange that would send a secret never runs.
    #[cfg(not(target_os = "android"))]
    apply_oauth_client_secret_baked(provider, &mut config);
    // The override file is found through a compile-time source path, which on an end user's
    // machine either does not exist or is not ours to trust, so only development builds read it.
    #[cfg(debug_assertions)]
    apply_oauth_client_config_override(provider, &mut config)?;
    #[cfg(not(target_os = "android"))]
    apply_oauth_client_secret_env(provider, &mut config);
    if config.client_id.trim().is_empty() {
        return Err(format!(
            "{provider} OAuth is not configured in this build; add the Syllepsis app client ID to crates/syllepsis-tauri/oauth-client-ids.json"
        ));
    }
    Ok(config)
}

#[cfg(debug_assertions)]
fn apply_oauth_client_config_override(
    provider: &str,
    config: &mut CloudSyncOAuthClientConfig,
) -> Result<(), String> {
    let local_path = Path::new(env!("CARGO_MANIFEST_DIR")).join(OAUTH_CLIENT_IDS_LOCAL_FILE);
    let text = match std::fs::read_to_string(&local_path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(format!(
                "read local OAuth client IDs from {}: {error}",
                local_path.display()
            ))
        }
    };
    let overrides: CloudSyncOAuthClientIdOverrides =
        serde_json::from_str(&text).map_err(|error| {
            format!(
                "parse local OAuth client IDs from {}: {error}",
                local_path.display()
            )
        })?;
    let provider_override = match provider {
        "google_drive" => overrides.google_drive,
        "dropbox" => overrides.dropbox,
        "onedrive" => overrides.onedrive,
        _ => None,
    };
    if let Some(provider_override) = provider_override {
        apply_oauth_client_config_fields(config, provider_override);
    }
    Ok(())
}

#[cfg(debug_assertions)]
fn apply_oauth_client_config_fields(
    config: &mut CloudSyncOAuthClientConfig,
    config_override: CloudSyncOAuthClientConfigOverride,
) {
    if let Some(client_id) = config_override.client_id {
        config.client_id = client_id;
    }
    if let Some(callback_port) = config_override.callback_port {
        config.callback_port = callback_port;
    }
    if let Some(client_secret) = config_override.client_secret {
        config.client_secret = Some(client_secret);
    }
}

/// Compile-time fallback for the OAuth client secret baked into release builds.
///
/// Shipped binaries have no runtime env var or local override file, so without this the
/// managed cloud sync (e.g. Google Drive) token exchange fails on end-user machines. The
/// secret is provided at build time via `SYLLEPSIS_GOOGLE_DRIVE_CLIENT_SECRET`. This is the
/// lowest-precedence source: a runtime env var or local override file still wins.
///
/// Embedding a desktop OAuth client secret is expected for Google's installed-app flow —
/// combined with PKCE the secret is not treated as confidential.
#[cfg(not(target_os = "android"))]
fn apply_oauth_client_secret_baked(provider: &str, config: &mut CloudSyncOAuthClientConfig) {
    let baked = match provider {
        "google_drive" => option_env!("SYLLEPSIS_GOOGLE_DRIVE_CLIENT_SECRET"),
        _ => None,
    };
    if let Some(secret) = baked.map(str::trim).filter(|secret| !secret.is_empty()) {
        config.client_secret = Some(secret.to_string());
    }
}

#[cfg(not(target_os = "android"))]
fn apply_oauth_client_secret_env(provider: &str, config: &mut CloudSyncOAuthClientConfig) {
    let env_var = match provider {
        "google_drive" => GOOGLE_DRIVE_CLIENT_SECRET_ENV_VAR,
        _ => return,
    };
    if let Some(secret) = std::env::var_os(env_var)
        .and_then(|value| value.into_string().ok())
        .map(|secret| secret.trim().to_string())
        .filter(|secret| !secret.is_empty())
    {
        config.client_secret = Some(secret);
    }
}

pub(super) fn require_oauth_client_id(provider: &str) -> Result<String, String> {
    Ok(oauth_client_config(provider)?.client_id.trim().to_string())
}
