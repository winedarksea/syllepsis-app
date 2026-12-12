//! Android-only native seams. On every other target this crate is empty: the app depends on it
//! only under `cfg(target_os = "android")`, and the workspace build must still compile it on desktop.
#![cfg(target_os = "android")]

mod device_conditions;
mod google_drive_auth;
mod picked_file;
mod secure_vault;

pub use device_conditions::{AndroidDeviceConditions, DeviceConditionsExt, DeviceConditionsReader};
pub use google_drive_auth::{
    DriveAuthorization, DriveAuthorizationError, GoogleDriveAuth, GoogleDriveAuthExt,
};
pub use picked_file::{PickedFileExt, PickedFileMetadataReader};
pub use secure_vault::{SecureVault, SecureVaultError, SecureVaultExt};

use tauri::{
    plugin::{Builder, TauriPlugin},
    Manager, Runtime,
};

/// Kotlin package of the plugin classes in `android/src/main/java`.
const ANDROID_PLUGIN_PACKAGE: &str = "com.syllepsis.androidplugin";

// Tauri keys an Android plugin handle by the Tauri plugin's name, so one Tauri plugin can host only
// one Kotlin class: registering a second under the same name replaces the first, and its commands
// then reach the wrong class ("No command authorize found for plugin ...SecureVaultPlugin").
const GOOGLE_DRIVE_AUTH_PLUGIN_NAME: &str = "syllepsis-android";
const SECURE_VAULT_PLUGIN_NAME: &str = "syllepsis-android-vault";
const DEVICE_CONDITIONS_PLUGIN_NAME: &str = "syllepsis-device";
const PICKED_FILE_PLUGIN_NAME: &str = "syllepsis-picked-file";

/// Play Services Drive authorization. Register together with [`init_secure_vault`].
pub fn init_google_drive_auth<R: Runtime>() -> TauriPlugin<R> {
    Builder::new(GOOGLE_DRIVE_AUTH_PLUGIN_NAME)
        .setup(|app, api| {
            let drive_handle =
                api.register_android_plugin(ANDROID_PLUGIN_PACKAGE, "GoogleDriveAuthPlugin")?;
            app.manage(GoogleDriveAuth::new(drive_handle));
            Ok(())
        })
        .build()
}

/// Keystore-backed secrets vault.
pub fn init_secure_vault<R: Runtime>() -> TauriPlugin<R> {
    Builder::new(SECURE_VAULT_PLUGIN_NAME)
        .setup(|app, api| {
            let vault_handle =
                api.register_android_plugin(ANDROID_PLUGIN_PACKAGE, "SecureVaultPlugin")?;
            app.manage(SecureVault::new(vault_handle));
            Ok(())
        })
        .build()
}

/// Charging, network, memory and thermal snapshot for local-AI scheduling.
pub fn init_device_conditions<R: Runtime>() -> TauriPlugin<R> {
    Builder::new(DEVICE_CONDITIONS_PLUGIN_NAME)
        .setup(|app, api| {
            let conditions_handle =
                api.register_android_plugin(ANDROID_PLUGIN_PACKAGE, "DeviceConditionsPlugin")?;
            app.manage(DeviceConditionsReader::new(conditions_handle));
            Ok(())
        })
        .build()
}

/// Display names of picked `content://` URIs, for naming their localized copies.
pub fn init_picked_file<R: Runtime>() -> TauriPlugin<R> {
    Builder::new(PICKED_FILE_PLUGIN_NAME)
        .setup(|app, api| {
            let picked_file_handle =
                api.register_android_plugin(ANDROID_PLUGIN_PACKAGE, "PickedFilePlugin")?;
            app.manage(PickedFileMetadataReader::new(picked_file_handle));
            Ok(())
        })
        .build()
}
