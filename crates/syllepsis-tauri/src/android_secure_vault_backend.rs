//! Wires the `syllepsis-android` plugin's Keystore vault into `secrets::android_vault` and warms
//! the process vault cache at startup.

use std::sync::Arc;

use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_syllepsis_android::{SecureVaultError, SecureVaultExt};

use crate::secrets::android_vault::{
    install_android_vault_backend, AndroidVaultBackend, AndroidVaultReadError,
};
use crate::secrets::KeyringVaultStore;
use crate::state::AppState;

struct PluginVaultBackend<R: Runtime> {
    app_handle: AppHandle<R>,
}

impl<R: Runtime> AndroidVaultBackend for PluginVaultBackend<R> {
    fn read_vault(&self) -> Result<Option<String>, AndroidVaultReadError> {
        self.app_handle
            .secure_vault()
            .read()
            .map_err(|error| match error {
                SecureVaultError::Unreadable => AndroidVaultReadError::Unreadable,
                SecureVaultError::Failed(message) => AndroidVaultReadError::Failed(message),
            })
    }

    fn write_vault(&self, contents: &str) -> Result<(), String> {
        self.app_handle
            .secure_vault()
            .write(contents)
            .map_err(|error| error.to_string())
    }
}

/// Install the plugin as the vault backend, then load the vault on a background thread.
///
/// Why a thread: setup runs on the Android main thread, and the plugin dispatches its Kotlin
/// command to that same thread, so a synchronous read here would deadlock. Why warm at all: sync
/// Tauri commands (PIN-lock status on book open, sync status) read secrets and hold the WebView JS
/// thread while they run; with the cache warm they never wait on the Keystore. A command that
/// races the warm-up waits on the cache mutex for one small decrypt, which is acceptable.
pub fn install_and_warm_android_secure_vault<R: Runtime>(app_handle: &AppHandle<R>) {
    let backend = PluginVaultBackend {
        app_handle: app_handle.clone(),
    };
    if let Err(error) = install_android_vault_backend(Arc::new(backend)) {
        tracing::error!(%error, "secrets: Android vault backend not installed");
        return;
    }
    let warm_up_app_handle = app_handle.clone();
    std::thread::spawn(move || {
        let state = warm_up_app_handle.state::<AppState>();
        let mut vault_cache = state.secrets_vault_cache.lock().unwrap();
        // A failed load is cached and reported by the first secret read, so only log it here.
        if let Err(error) = vault_cache.preload(&mut KeyringVaultStore::new()) {
            tracing::warn!(%error, "secrets: Android vault warm-up failed");
        }
    });
}
