//! Rust face of `SecureVaultPlugin.kt`: one opaque string (the app's whole secrets vault as JSON)
//! encrypted with a non-exportable AndroidKeyStore AES-GCM key and stored in `noBackupFilesDir`.

use serde::{Deserialize, Serialize};
use tauri::{
    plugin::{mobile::PluginInvokeError, PluginHandle},
    Manager, Runtime,
};

/// Error code the Kotlin side rejects with when the vault file exists but cannot be decrypted.
const VAULT_UNREADABLE_CODE: &str = "VaultUnreadable";

#[derive(Debug, thiserror::Error)]
pub enum SecureVaultError {
    /// The file exists but its key is gone or invalidated, or the ciphertext fails authentication.
    /// Retrying cannot help: the stored secrets are lost and must be re-entered.
    #[error("the secure vault exists but cannot be decrypted")]
    Unreadable,
    #[error("secure vault operation failed: {0}")]
    Failed(String),
}

impl From<PluginInvokeError> for SecureVaultError {
    fn from(error: PluginInvokeError) -> Self {
        match &error {
            PluginInvokeError::InvokeRejected(rejection)
                if rejection.code.as_deref() == Some(VAULT_UNREADABLE_CODE) =>
            {
                Self::Unreadable
            }
            _ => Self::Failed(error.to_string()),
        }
    }
}

#[derive(Deserialize)]
struct ReadVaultResponse {
    #[serde(default)]
    contents: Option<String>,
}

#[derive(Serialize)]
struct WriteVaultArgs<'a> {
    contents: &'a str,
}

pub struct SecureVault<R: Runtime>(PluginHandle<R>);

impl<R: Runtime> SecureVault<R> {
    pub(crate) fn new(handle: PluginHandle<R>) -> Self {
        Self(handle)
    }

    /// `None` when no vault has been written yet. Blocks until the Kotlin command resolves; the
    /// command is dispatched to the Android main thread, so calling this from that thread deadlocks.
    pub fn read(&self) -> Result<Option<String>, SecureVaultError> {
        let response: ReadVaultResponse = self.0.run_mobile_plugin("read_vault", ())?;
        Ok(response.contents)
    }

    /// Replaces the whole vault atomically. Same threading rule as [`Self::read`].
    pub fn write(&self, contents: &str) -> Result<(), SecureVaultError> {
        Ok(self
            .0
            .run_mobile_plugin("write_vault", WriteVaultArgs { contents })?)
    }
}

pub trait SecureVaultExt<R: Runtime> {
    fn secure_vault(&self) -> &SecureVault<R>;
}

impl<R: Runtime, T: Manager<R>> SecureVaultExt<R> for T {
    fn secure_vault(&self) -> &SecureVault<R> {
        self.state::<SecureVault<R>>().inner()
    }
}
