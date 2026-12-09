//! Android's [`VaultStore`]: the vault document lives in a file encrypted with an AndroidKeyStore
//! key, reached through a backend the app installs at startup (the `syllepsis-android` plugin).
//!
//! Why a backend trait instead of calling the plugin here: the plugin handle is generic over the
//! Tauri runtime and only exists after the app is built, while every vault caller constructs a
//! plain [`super::KeyringVaultStore`]. Keeping the seam runtime-free also lets desktop tests drive
//! this logic with a fake backend.

use std::sync::{Arc, OnceLock};

use super::VaultStore;

/// How a backend read can fail. `Unreadable` is permanent (the Keystore key is gone or the file
/// fails authentication); `Failed` may be transient and is surfaced as an error.
#[derive(Debug)]
pub enum AndroidVaultReadError {
    Unreadable,
    Failed(String),
}

/// Persists the serialized vault. Implementations block until the platform call finishes and must
/// not be called from the Android main thread (the plugin command is dispatched there).
pub trait AndroidVaultBackend: Send + Sync {
    /// `None` when no vault has been written on this device yet.
    fn read_vault(&self) -> Result<Option<String>, AndroidVaultReadError>;
    fn write_vault(&self, contents: &str) -> Result<(), String>;
}

static INSTALLED_ANDROID_VAULT_BACKEND: OnceLock<Arc<dyn AndroidVaultBackend>> = OnceLock::new();

/// Install the process-wide backend. Called once from app setup, before anything reads secrets.
pub fn install_android_vault_backend(backend: Arc<dyn AndroidVaultBackend>) -> Result<(), String> {
    INSTALLED_ANDROID_VAULT_BACKEND
        .set(backend)
        .map_err(|_| "the Android secret vault backend is already installed".to_string())
}

/// A [`VaultStore`] over an optional backend. A missing backend is an error rather than an
/// in-memory stand-in: silently using memory is exactly the "Connected, but gone after restart"
/// bug this store replaces.
pub struct AndroidBackedVaultStore {
    backend: Option<Arc<dyn AndroidVaultBackend>>,
}

impl AndroidBackedVaultStore {
    pub fn installed() -> Self {
        Self {
            backend: INSTALLED_ANDROID_VAULT_BACKEND.get().cloned(),
        }
    }

    fn backend(&self) -> Result<&dyn AndroidVaultBackend, String> {
        self.backend
            .as_deref()
            .ok_or_else(|| "the Android secret vault backend is not installed yet".to_string())
    }
}

impl VaultStore for AndroidBackedVaultStore {
    fn get_vault(&self) -> Result<Option<String>, String> {
        match self.backend()?.read_vault() {
            Ok(contents) => Ok(contents),
            // Starting empty keeps the app usable (the user reconnects and re-enters keys);
            // failing instead would lock every secret feature until the file was deleted by hand.
            // The next save replaces the unreadable file, which is why this must be logged.
            Err(AndroidVaultReadError::Unreadable) => {
                tracing::warn!(
                    "secrets: the Android secret vault cannot be decrypted (Keystore key lost or \
                     invalidated); starting from an empty vault, and the next save replaces the \
                     unreadable file"
                );
                Ok(None)
            }
            Err(AndroidVaultReadError::Failed(error)) => {
                Err(format!("read Android secret vault: {error}"))
            }
        }
    }

    fn set_vault(&mut self, value: &str) -> Result<(), String> {
        self.backend()?
            .write_vault(value)
            .map_err(|error| format!("write Android secret vault: {error}"))
    }

    // Legacy per-field items never existed on Android (this target shipped after the vault
    // migration), so the legacy accessors are inert.
    fn get_legacy(&self, _service: &str, _account: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn delete_legacy(&mut self, _service: &str, _account: &str) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::secrets::{CachedSecretsVault, LlmSecret, SyncTokens};

    /// Stands in for the Keystore file: `stored` is the decrypted contents, `unreadable` makes
    /// reads fail the way a lost key does.
    #[derive(Default)]
    struct FakeVaultBackend {
        stored: Mutex<Option<String>>,
        unreadable: Mutex<bool>,
        read_failure: Option<String>,
    }

    impl AndroidVaultBackend for FakeVaultBackend {
        fn read_vault(&self) -> Result<Option<String>, AndroidVaultReadError> {
            if let Some(failure) = &self.read_failure {
                return Err(AndroidVaultReadError::Failed(failure.clone()));
            }
            if *self.unreadable.lock().unwrap() {
                return Err(AndroidVaultReadError::Unreadable);
            }
            Ok(self.stored.lock().unwrap().clone())
        }

        fn write_vault(&self, contents: &str) -> Result<(), String> {
            *self.stored.lock().unwrap() = Some(contents.to_string());
            *self.unreadable.lock().unwrap() = false;
            Ok(())
        }
    }

    fn store_over(backend: &Arc<FakeVaultBackend>) -> AndroidBackedVaultStore {
        AndroidBackedVaultStore {
            backend: Some(backend.clone() as Arc<dyn AndroidVaultBackend>),
        }
    }

    fn dropbox_tokens() -> SyncTokens {
        SyncTokens {
            access_token: Some("access".to_string()),
            refresh_token: Some("refresh".to_string()),
            access_token_expires_at_unix_seconds: None,
        }
    }

    #[test]
    fn android_vault_write_round_trips_across_a_fresh_process_cache() {
        let backend = Arc::new(FakeVaultBackend::default());
        let mut cache = CachedSecretsVault::default();
        cache
            .write_sync_tokens(&mut store_over(&backend), "dropbox", dropbox_tokens())
            .unwrap();

        // A new cache models an app restart: the tokens must come back from the backend.
        let mut restarted_cache = CachedSecretsVault::default();
        let tokens = restarted_cache
            .read_sync_tokens(&mut store_over(&backend), "dropbox")
            .unwrap();
        assert_eq!(tokens, Some(dropbox_tokens()));
    }

    #[test]
    fn android_vault_unreadable_starts_empty_and_keeps_working() {
        let backend = Arc::new(FakeVaultBackend::default());
        *backend.stored.lock().unwrap() = Some("undecryptable".to_string());
        *backend.unreadable.lock().unwrap() = true;
        let mut cache = CachedSecretsVault::default();

        let tokens = cache
            .read_sync_tokens(&mut store_over(&backend), "dropbox")
            .unwrap();
        assert_eq!(tokens, None);

        let llm_secret = LlmSecret {
            api_key: Some("key".to_string()),
            base_url: None,
        };
        cache
            .write_llm_secret(&mut store_over(&backend), "anthropic", llm_secret.clone())
            .unwrap();
        let mut restarted_cache = CachedSecretsVault::default();
        let reread = restarted_cache
            .read_llm_secret(&mut store_over(&backend), "anthropic")
            .unwrap();
        assert_eq!(reread, Some(llm_secret));
    }

    #[test]
    fn android_vault_without_installed_backend_errors_instead_of_using_memory() {
        let mut uninstalled = AndroidBackedVaultStore { backend: None };
        assert!(uninstalled.get_vault().is_err());
        assert!(uninstalled.set_vault("{}").is_err());

        let mut cache = CachedSecretsVault::default();
        let mut uninstalled = AndroidBackedVaultStore { backend: None };
        assert!(cache.read_sync_tokens(&mut uninstalled, "dropbox").is_err());
    }

    #[test]
    fn android_vault_transient_read_failure_is_an_error_not_an_empty_vault() {
        let backend = Arc::new(FakeVaultBackend {
            read_failure: Some("keystore busy".to_string()),
            ..Default::default()
        });
        let mut cache = CachedSecretsVault::default();
        let error = cache
            .read_sync_tokens(&mut store_over(&backend), "dropbox")
            .unwrap_err();
        assert!(error.contains("keystore busy"), "{error}");
        // A write must not replace the vault while it could not be read.
        assert!(cache
            .write_sync_tokens(&mut store_over(&backend), "dropbox", dropbox_tokens())
            .is_err());
        assert_eq!(*backend.stored.lock().unwrap(), None);
    }
}
