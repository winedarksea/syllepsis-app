//! Machine-local config for the embedded search API server.
//! Stored in `app_data_dir/search-api.json`; never synced (it's machine-local by design).

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

// Operational constants of the search API server. Not persisted in `search-api.json`: they are
// tuning, not user settings.

/// Bearer token length before encoding (256 bits).
const SEARCH_API_TOKEN_BYTES: usize = 32;

/// How long `ServerHandle::stop()` lets in-flight requests finish before aborting the server
/// task. A search can wait behind a long local generation, and a restart must not hang on it.
pub const SEARCH_API_GRACEFUL_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchApiConfig {
    pub enabled: bool,
    pub port: u16,
    /// Random bearer token; `None` until the user first enables the API (generated on enable).
    pub token: Option<String>,
}

impl Default for SearchApiConfig {
    fn default() -> Self {
        SearchApiConfig {
            enabled: false,
            port: 57384,
            token: None,
        }
    }
}

impl SearchApiConfig {
    pub fn path(app_data_dir: &Path) -> PathBuf {
        app_data_dir.join("search-api.json")
    }

    pub fn load(app_data_dir: &Path) -> Self {
        let path = Self::path(app_data_dir);
        if !path.exists() {
            return Self::default();
        }
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, app_data_dir: &Path) -> Result<(), String> {
        let path = Self::path(app_data_dir);
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())
    }

    /// Replace the token with 32 bytes from the OS entropy source, base64url-encoded.
    ///
    /// Errors instead of falling back: a token built from unread (zeroed) bytes is a fixed,
    /// guessable credential over the user's whole book.
    pub fn generate_token(&mut self) -> Result<(), String> {
        use rand::{rngs::OsRng, TryRngCore};
        let mut bytes = [0u8; SEARCH_API_TOKEN_BYTES];
        OsRng.try_fill_bytes(&mut bytes).map_err(|error| {
            format!("search API: could not read OS randomness for the token: {error}")
        })?;
        self.token = Some(URL_SAFE_NO_PAD.encode(bytes));
        Ok(())
    }
}
