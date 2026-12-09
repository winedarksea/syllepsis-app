//! Android's Google Drive credential source: Play Services `AuthorizationClient` instead of vault
//! tokens. Play Services owns the grant and its refresh, so nothing is stored: no refresh token,
//! no client secret. The platform call sits behind [`NativeGoogleDriveAuthorizer`] so the cache,
//! error mapping, connect and revoke logic here run (and are tested) on desktop; only the plugin
//! binding (`native_google_drive_plugin.rs`) is Android-only.

use std::sync::OnceLock;

use super::*;

pub(super) const NATIVE_GOOGLE_DRIVE_PROVIDER: &str = "google_drive";

// Constructed only by the Android plugin binding (and tests).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NativeDriveAuthorizationError {
    /// Consent must be (re)granted through UI; a silent request never shows it.
    ConsentRequired,
    Failed(String),
}

/// Play Services authorization. Both calls block until Play Services answers, and on Android the
/// plugin runs its Kotlin side on the main thread, so they must never be called from it (sync
/// Tauri commands run there): only from workers.
pub(crate) trait NativeGoogleDriveAuthorizer: Send + Sync {
    /// `interactive: false` never shows UI and returns `ConsentRequired` instead.
    fn authorize(&self, interactive: bool) -> Result<String, NativeDriveAuthorizationError>;
    /// Drop Play Services' cached copy of `access_token`; it otherwise keeps handing out a token
    /// the server has revoked.
    fn clear_token(&self, access_token: &str) -> Result<(), String>;
}

/// Whether `provider`'s grant comes from the platform rather than vault tokens on this build.
pub(super) fn provider_uses_native_authorization(provider: &str) -> bool {
    cfg!(target_os = "android") && provider == NATIVE_GOOGLE_DRIVE_PROVIDER
}

/// The installed authorizer plus the connection-markers path, which `credentials_for` (called
/// deep in sync passes, without an `AppHandle`) needs to honour a disconnect.
pub(crate) struct NativeGoogleDriveInstallation {
    pub(crate) authorizer: Arc<dyn NativeGoogleDriveAuthorizer>,
    pub(crate) connection_markers_path: PathBuf,
}

static INSTALLED_NATIVE_GOOGLE_DRIVE: OnceLock<NativeGoogleDriveInstallation> = OnceLock::new();

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn install_native_google_drive_authorizer(
    installation: NativeGoogleDriveInstallation,
) -> Result<(), String> {
    INSTALLED_NATIVE_GOOGLE_DRIVE
        .set(installation)
        .map_err(|_| "native Google Drive authorizer is already installed".to_string())
}

pub(super) fn installed_native_google_drive(
) -> Result<&'static NativeGoogleDriveInstallation, String> {
    INSTALLED_NATIVE_GOOGLE_DRIVE
        .get()
        .ok_or_else(|| "Google Drive authorization is not available in this build".to_string())
}

/// Production entry for `credentials_for` on Android.
pub(super) fn native_google_drive_credentials(
    state: &AppState,
) -> Result<CloudCredentials, CloudCredentialsError> {
    let installation = installed_native_google_drive()?;
    let provider_is_marked_connected =
        load_cloud_sync_connection_markers_from_path(&installation.connection_markers_path)?
            .contains(NATIVE_GOOGLE_DRIVE_PROVIDER);
    native_google_drive_credentials_with(
        state,
        installation.authorizer.as_ref(),
        provider_is_marked_connected,
        SystemTime::now(),
    )
}

/// Serve the process-cached token while it is inside its assumed lifetime, else ask Play Services
/// silently. `ConsentRequired` is a lost grant (needs_reconnect, recorded by the caller); any
/// other failure is transient. A provider the user disconnected stays disconnected even though
/// Play Services may still hold a grant (e.g. the revoke failed offline). The fetched token is
/// cached only if no connect or disconnect ran during the fetch (`credential_cache_generation`).
pub(super) fn native_google_drive_credentials_with(
    state: &AppState,
    authorizer: &dyn NativeGoogleDriveAuthorizer,
    provider_is_marked_connected: bool,
    now: SystemTime,
) -> Result<CloudCredentials, CloudCredentialsError> {
    let provider = NATIVE_GOOGLE_DRIVE_PROVIDER;
    if !provider_is_marked_connected {
        return Err(CloudCredentialsError::NotConnected {
            provider: provider.to_string(),
        });
    }
    if let Some(cached) = cached_sync_credentials(state, provider)
        .filter(|credentials| native_access_token_is_current(credentials, now))
    {
        return Ok(cached);
    }
    let generation_at_fetch_start = current_grant_generation(state, provider);
    let access_token = authorizer
        .authorize(false)
        .map_err(native_silent_authorization_error)?;
    let credentials = native_credentials_for_access_token(access_token, now)?;
    cache_sync_credentials_if_grant_generation_is(
        state,
        provider,
        generation_at_fetch_start,
        &credentials,
    );
    Ok(credentials)
}

/// `ConsentRequired` from a silent request is a lost grant; anything else is transient.
pub(super) fn native_silent_authorization_error(
    error: NativeDriveAuthorizationError,
) -> CloudCredentialsError {
    match error {
        NativeDriveAuthorizationError::ConsentRequired => CloudCredentialsError::AuthExpired {
            provider: NATIVE_GOOGLE_DRIVE_PROVIDER.to_string(),
            detail: "Google Play services needs consent again".to_string(),
        },
        NativeDriveAuthorizationError::Failed(detail) => {
            CloudCredentialsError::Unavailable { detail }
        }
    }
}

/// `AuthorizationResult` carries no expiry, so the token is trusted for an assumed lifetime
/// shorter than Google's one hour.
fn native_access_token_is_current(credentials: &CloudCredentials, now: SystemTime) -> bool {
    credentials.access_token.is_some()
        && credentials
            .access_token_expires_at
            .is_some_and(|expires_at| now < expires_at)
}

/// OpenDAL takes the desktop client ID beside the token; Play Services needs no client config.
pub(super) fn native_credentials_for_access_token(
    access_token: String,
    now: SystemTime,
) -> Result<CloudCredentials, String> {
    Ok(CloudCredentials {
        client_id: require_oauth_client_id(NATIVE_GOOGLE_DRIVE_PROVIDER)?,
        client_secret: None,
        access_token: Some(access_token),
        access_token_expires_at: now.checked_add(ANDROID_DRIVE_ACCESS_TOKEN_ASSUMED_LIFETIME),
        refresh_token: None,
    })
}

/// Interactive connect. Play Services' cached token is cleared first: after a revoke elsewhere
/// (a desktop disconnect revokes the shared drive.file grant) it would keep returning the dead
/// token, so "Reconnect" would not recover. With a live grant the interactive call then returns a
/// fresh token without showing UI.
pub(super) fn connect_native_google_drive_with(
    state: &AppState,
    authorizer: &dyn NativeGoogleDriveAuthorizer,
    markers_path: &Path,
    now: SystemTime,
) -> Result<CloudSyncProviderStatus, String> {
    let provider = NATIVE_GOOGLE_DRIVE_PROVIDER;
    let descriptor = descriptor_for(provider)?;
    // Any silent fetch already running belongs to the grant being replaced.
    let connect_generation = bump_grant_generation(state, provider);
    if let Ok(possibly_stale_token) = authorizer.authorize(false) {
        // Not fatal: with a live grant the old token still works for the connect below.
        if let Err(error) = authorizer.clear_token(&possibly_stale_token) {
            tracing::warn!(%error, "could not clear the cached Google Drive token before connect");
        }
    }
    remove_cached_sync_credentials(state, provider);
    let access_token = authorizer.authorize(true).map_err(|error| match error {
        NativeDriveAuthorizationError::ConsentRequired => {
            "Google Drive access was not granted".to_string()
        }
        NativeDriveAuthorizationError::Failed(detail) => detail,
    })?;
    let credentials = native_credentials_for_access_token(access_token, now)?;
    mark_cloud_sync_provider_connected_at_path(markers_path, provider, true)?;
    clear_recorded_cloud_sync_provider_needs_reconnect(state, provider);
    cache_sync_credentials_if_grant_generation_is(
        state,
        provider,
        connect_generation,
        &credentials,
    );
    Ok(CloudSyncProviderStatus {
        provider: descriptor.provider,
        display_name: descriptor.display_name,
        connected: true,
        needs_reconnect: false,
        requires_loro: true,
        active_for_current_book: false,
    })
}

/// The token to revoke on disconnect: whatever Play Services holds now. `ConsentRequired` means
/// there is no grant left, so nothing to revoke. A failed lookup is reported like an unreadable
/// vault, since a live grant may remain; if this process still caches a token, that one is
/// revoked and cleared instead, so Play Services does not keep handing it out.
pub(super) fn native_google_drive_revocable_tokens(
    state: &AppState,
    authorizer: &dyn NativeGoogleDriveAuthorizer,
) -> (RevocableTokens, Option<String>) {
    let cached_access_token = || {
        cached_sync_credentials(state, NATIVE_GOOGLE_DRIVE_PROVIDER)
            .and_then(|credentials| credentials.access_token)
    };
    match authorizer.authorize(false) {
        Ok(access_token) => (
            RevocableTokens {
                access_token: Some(access_token),
                refresh_token: None,
            },
            None,
        ),
        Err(NativeDriveAuthorizationError::ConsentRequired) => (RevocableTokens::default(), None),
        Err(NativeDriveAuthorizationError::Failed(detail)) => match cached_access_token() {
            Some(access_token) => (
                RevocableTokens {
                    access_token: Some(access_token),
                    refresh_token: None,
                },
                None,
            ),
            None => (RevocableTokens::default(), Some(detail)),
        },
    }
}

/// Revoke at Google, then clear Play Services' cached copy either way: a token Google already
/// revoked must not be handed out again, and clearing a live one only costs a re-fetch.
pub(super) fn revoke_native_google_drive_grant_with(
    authorizer: &dyn NativeGoogleDriveAuthorizer,
    tokens: &RevocableTokens,
    revoke_google_token: &mut impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let access_token = tokens
        .access_token
        .as_deref()
        .ok_or_else(|| "no Google token to revoke".to_string())?;
    let revoke_result = revoke_google_token(access_token);
    let clear_result = authorizer.clear_token(access_token);
    revoke_result?;
    clear_result.map_err(|error| format!("revoked, but clearing the device token failed: {error}"))
}
