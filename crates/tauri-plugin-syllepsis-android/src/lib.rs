//! Android-only native seams. On every other target this crate is empty: the app depends on it
//! only under `cfg(target_os = "android")`, and the workspace build must still compile it on desktop.
#![cfg(target_os = "android")]

mod google_drive_auth;

pub use google_drive_auth::{
    DriveAuthorization, DriveAuthorizationError, GoogleDriveAuth, GoogleDriveAuthExt,
};

use tauri::{
    plugin::{Builder, TauriPlugin},
    Manager, Runtime,
};

/// Kotlin package of the plugin classes in `android/src/main/java`.
const ANDROID_PLUGIN_PACKAGE: &str = "com.syllepsis.androidplugin";

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("syllepsis-android")
        .setup(|app, api| {
            let drive_handle =
                api.register_android_plugin(ANDROID_PLUGIN_PACKAGE, "GoogleDriveAuthPlugin")?;
            app.manage(GoogleDriveAuth::new(drive_handle));
            Ok(())
        })
        .build()
}
