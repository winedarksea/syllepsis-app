//! The production [`VaultStore`]: one OS keychain item on desktop, a Keystore-encrypted file
//! (through the `syllepsis-android` plugin, see `secrets_android_vault.rs`) on Android.

use super::VaultStore;

#[cfg(not(target_os = "android"))]
const SECRETS_KEYCHAIN_SERVICE: &str = "syllepsis.secrets";
#[cfg(not(target_os = "android"))]
const DEVELOPMENT_SECRETS_KEYCHAIN_SERVICE: &str = "syllepsis.secrets.dev";
#[cfg(not(target_os = "android"))]
const VAULT_ACCOUNT: &str = "vault";

/// Vault backed by the OS keychain — except on Android, where `keyring` has no backend (see the
/// Cargo.toml target split): there it delegates to the installed Keystore vault backend.
pub struct KeyringVaultStore;

impl KeyringVaultStore {
    pub fn new() -> Self {
        KeyringVaultStore
    }
}

impl Default for KeyringVaultStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(target_os = "android"))]
impl VaultStore for KeyringVaultStore {
    fn get_vault(&self) -> Result<Option<String>, String> {
        keyring_get(secrets_keychain_service(), VAULT_ACCOUNT)
    }

    fn set_vault(&mut self, value: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(secrets_keychain_service(), VAULT_ACCOUNT)
            .map_err(|e| format!("open keychain entry: {e}"))?;
        entry
            .set_password(value)
            .map_err(|e| format!("write keychain entry: {e}"))
    }

    fn get_legacy(&self, service: &str, account: &str) -> Result<Option<String>, String> {
        keyring_get(service, account)
    }

    fn delete_legacy(&mut self, service: &str, account: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(service, account)
            .map_err(|e| format!("open keychain entry: {e}"))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("delete keychain entry: {e}")),
        }
    }
}

#[cfg(target_os = "android")]
impl VaultStore for KeyringVaultStore {
    fn get_vault(&self) -> Result<Option<String>, String> {
        super::android_vault::AndroidBackedVaultStore::installed().get_vault()
    }

    fn set_vault(&mut self, value: &str) -> Result<(), String> {
        super::android_vault::AndroidBackedVaultStore::installed().set_vault(value)
    }

    fn get_legacy(&self, service: &str, account: &str) -> Result<Option<String>, String> {
        super::android_vault::AndroidBackedVaultStore::installed().get_legacy(service, account)
    }

    fn delete_legacy(&mut self, service: &str, account: &str) -> Result<(), String> {
        super::android_vault::AndroidBackedVaultStore::installed().delete_legacy(service, account)
    }
}

#[cfg(not(target_os = "android"))]
fn keyring_get(service: &str, account: &str) -> Result<Option<String>, String> {
    let entry =
        keyring::Entry::new(service, account).map_err(|e| format!("open keychain entry: {e}"))?;
    match entry.get_password() {
        Ok(secret) => Ok(Some(secret)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("read keychain entry: {e}")),
    }
}

#[cfg(not(target_os = "android"))]
fn secrets_keychain_service() -> &'static str {
    if cfg!(debug_assertions) {
        DEVELOPMENT_SECRETS_KEYCHAIN_SERVICE
    } else {
        SECRETS_KEYCHAIN_SERVICE
    }
}
