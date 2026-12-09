//! Rust face of `GoogleDriveAuthPlugin.kt` (Play Services `AuthorizationClient`, scope `drive.file`).
//! Play Services matches the app by package name + signing SHA-1, so no client ID or secret ships.

use serde::{Deserialize, Serialize};
use tauri::{
    plugin::{mobile::PluginInvokeError, PluginHandle},
    Manager, Runtime,
};

/// Error code the Kotlin side rejects with when a silent authorize would need the consent UI.
const CONSENT_REQUIRED_CODE: &str = "ConsentRequired";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveAuthorization {
    pub access_token: String,
}

#[derive(Debug, thiserror::Error)]
pub enum DriveAuthorizationError {
    /// The user must grant (or re-grant) access interactively; never shown during background sync.
    #[error("Google Drive access needs the user's consent")]
    ConsentRequired,
    #[error("Google Drive authorization failed: {0}")]
    Failed(String),
}

impl From<PluginInvokeError> for DriveAuthorizationError {
    fn from(error: PluginInvokeError) -> Self {
        match &error {
            PluginInvokeError::InvokeRejected(rejection)
                if rejection.code.as_deref() == Some(CONSENT_REQUIRED_CODE) =>
            {
                Self::ConsentRequired
            }
            _ => Self::Failed(error.to_string()),
        }
    }
}

#[derive(Serialize)]
struct AuthorizeArgs {
    interactive: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClearTokenArgs<'a> {
    access_token: &'a str,
}

pub struct GoogleDriveAuth<R: Runtime>(PluginHandle<R>);

impl<R: Runtime> GoogleDriveAuth<R> {
    pub(crate) fn new(handle: PluginHandle<R>) -> Self {
        Self(handle)
    }

    /// `interactive: false` never shows UI: it returns `ConsentRequired` instead. Blocks until the
    /// Kotlin side resolves, so call it off the WebView-blocking command path.
    pub fn authorize(
        &self,
        interactive: bool,
    ) -> Result<DriveAuthorization, DriveAuthorizationError> {
        Ok(self
            .0
            .run_mobile_plugin("authorize", AuthorizeArgs { interactive })?)
    }

    /// Drops Play Services' cached access token, which it otherwise keeps returning after a
    /// server-side revoke. The app calls it before an interactive connect, after a revoke, and
    /// when Google's tokeninfo endpoint rejects the token after a failed cloud operation (OpenDAL
    /// does not surface a 401 as such). Revoking itself is a POST to Google's revoke endpoint
    /// (shared with desktop): RevokeAccessRequest needs an Account that AuthorizationResult
    /// doesn't supply without extra identity scopes.
    pub fn clear_token(&self, access_token: &str) -> Result<(), DriveAuthorizationError> {
        Ok(self
            .0
            .run_mobile_plugin("clearToken", ClearTokenArgs { access_token })?)
    }
}

pub trait GoogleDriveAuthExt<R: Runtime> {
    fn google_drive_auth(&self) -> &GoogleDriveAuth<R>;
}

impl<R: Runtime, T: Manager<R>> GoogleDriveAuthExt<R> for T {
    fn google_drive_auth(&self) -> &GoogleDriveAuth<R> {
        self.state::<GoogleDriveAuth<R>>().inner()
    }
}
