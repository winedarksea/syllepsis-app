//! Binds the `syllepsis-android` plugin's Play Services authorization to
//! [`NativeGoogleDriveAuthorizer`] at startup.

use tauri_plugin_syllepsis_android::{DriveAuthorizationError, GoogleDriveAuthExt};

use super::*;

struct PluginNativeGoogleDriveAuthorizer {
    app_handle: AppHandle,
}

impl NativeGoogleDriveAuthorizer for PluginNativeGoogleDriveAuthorizer {
    fn authorize(&self, interactive: bool) -> Result<String, NativeDriveAuthorizationError> {
        self.app_handle
            .google_drive_auth()
            .authorize(interactive)
            .map(|authorization| authorization.access_token)
            .map_err(|error| match error {
                DriveAuthorizationError::ConsentRequired => {
                    NativeDriveAuthorizationError::ConsentRequired
                }
                DriveAuthorizationError::Failed(detail) => {
                    NativeDriveAuthorizationError::Failed(detail)
                }
            })
    }

    fn clear_token(&self, access_token: &str) -> Result<(), String> {
        self.app_handle
            .google_drive_auth()
            .clear_token(access_token)
            .map_err(|error| error.to_string())
    }
}

/// Call from setup, after the plugin is registered. Only installs: nothing here calls into the
/// plugin, which would deadlock on the main thread setup runs on.
pub fn install_native_google_drive_authorization(app_handle: &AppHandle) {
    let result =
        cloud_sync_connection_markers_path(app_handle).and_then(|connection_markers_path| {
            install_native_google_drive_authorizer(NativeGoogleDriveInstallation {
                authorizer: Arc::new(PluginNativeGoogleDriveAuthorizer {
                    app_handle: app_handle.clone(),
                }),
                connection_markers_path,
            })
        });
    if let Err(error) = result {
        tracing::error!(%error, "Google Drive: native authorization not installed");
    }
}
