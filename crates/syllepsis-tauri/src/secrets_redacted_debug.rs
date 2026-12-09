//! Manual `Debug` impls for the vault's secret-bearing types.
//!
//! A derived `Debug` prints tokens and keys verbatim, and one `{:?}` in a log line or error would
//! then persist them to the log files users export. These impls show only whether a secret is
//! present. Credential types private to their command modules use [`redacted_secret`] the same way.

use std::fmt;

use crate::secrets::{LlmSecret, StoredBookKey, SyncTokens};

/// Shown in place of a secret's value.
pub(crate) const REDACTED_SECRET_PLACEHOLDER: &str = "<redacted>";

/// `Some("<redacted>")` / `None`: keeps "is it set?" visible for debugging without the value.
pub(crate) fn redacted_secret(secret: &Option<String>) -> Option<&'static str> {
    secret.as_ref().map(|_| REDACTED_SECRET_PLACEHOLDER)
}

impl fmt::Debug for SyncTokens {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SyncTokens")
            .field("access_token", &redacted_secret(&self.access_token))
            .field("refresh_token", &redacted_secret(&self.refresh_token))
            .field(
                "access_token_expires_at_unix_seconds",
                &self.access_token_expires_at_unix_seconds,
            )
            .finish()
    }
}

impl fmt::Debug for LlmSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // base_url is configuration, not a secret, but a self-hosted URL can embed a key.
        formatter
            .debug_struct("LlmSecret")
            .field("api_key", &redacted_secret(&self.api_key))
            .field("base_url", &redacted_secret(&self.base_url))
            .finish()
    }
}

impl fmt::Debug for StoredBookKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StoredBookKey")
            .field("key_b64", &REDACTED_SECRET_PLACEHOLDER)
            .field("key_id", &self.key_id)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::SecretsVault;

    const ACCESS_TOKEN_VALUE: &str = "access-token-value-must-not-leak";
    const REFRESH_TOKEN_VALUE: &str = "refresh-token-value-must-not-leak";
    const API_KEY_VALUE: &str = "sk-api-key-value-must-not-leak";
    const BOOK_KEY_VALUE: &str = "Ym9vay1rZXktdmFsdWUtbXVzdC1ub3QtbGVhaw==";

    #[test]
    fn secrets_vault_debug_redacts_every_secret_value() {
        let mut vault = SecretsVault::default();
        vault.sync.insert(
            "dropbox".to_string(),
            SyncTokens {
                access_token: Some(ACCESS_TOKEN_VALUE.to_string()),
                refresh_token: Some(REFRESH_TOKEN_VALUE.to_string()),
                access_token_expires_at_unix_seconds: None,
            },
        );
        vault.llm.insert(
            "anthropic".to_string(),
            LlmSecret {
                api_key: Some(API_KEY_VALUE.to_string()),
                base_url: None,
            },
        );
        vault.pinlock.insert(
            "book".to_string(),
            StoredBookKey {
                key_b64: BOOK_KEY_VALUE.to_string(),
                key_id: "key-id".to_string(),
            },
        );

        let debug_output = format!("{vault:?}");

        for secret in [
            ACCESS_TOKEN_VALUE,
            REFRESH_TOKEN_VALUE,
            API_KEY_VALUE,
            BOOK_KEY_VALUE,
        ] {
            assert!(
                !debug_output.contains(secret),
                "{secret} leaked: {debug_output}"
            );
        }
        assert!(debug_output.contains(REDACTED_SECRET_PLACEHOLDER));
        assert!(debug_output.contains("base_url: None"));
    }
}
