//! Single keychain "secrets vault" shared by the sync and cloud-LLM subsystems.
//!
//! macOS attaches one access-control list (and therefore one "Always Allow") per keychain *item*,
//! so every distinct item the app touches is a separate prompt. To collapse all persistent secrets
//! behind a single "Always Allow", every secret lives as one JSON document in one keychain item
//! (service [`SECRETS_KEYCHAIN_SERVICE`], account [`VAULT_ACCOUNT`]). On the first launch after this
//! lands we migrate any legacy per-field items written by earlier builds, then delete them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[cfg(not(target_os = "android"))]
const SECRETS_KEYCHAIN_SERVICE: &str = "syllepsis.secrets";
#[cfg(not(target_os = "android"))]
const DEVELOPMENT_SECRETS_KEYCHAIN_SERVICE: &str = "syllepsis.secrets.dev";
#[cfg(not(target_os = "android"))]
const VAULT_ACCOUNT: &str = "vault";

/// Legacy per-field keychain items, read once during migration and then deleted.
const LEGACY_SYNC_KEYCHAIN_SERVICE: &str = "syllepsis.sync";
const LEGACY_DEVELOPMENT_SYNC_KEYCHAIN_SERVICE: &str = "syllepsis.sync.dev";
const LEGACY_LLM_KEYCHAIN_SERVICE: &str = "syllepsis.llm";
const ACCESS_TOKEN_FIELD: &str = "access-token";
const REFRESH_TOKEN_FIELD: &str = "refresh-token";
const OAUTH_STATE_FIELD: &str = "oauth-state";
const CODE_VERIFIER_FIELD: &str = "code-verifier";
const API_KEY_FIELD: &str = "api-key";
const BASE_URL_FIELD: &str = "base-url";

/// Sync providers whose legacy items we look for during migration.
const LEGACY_SYNC_PROVIDERS: &[&str] = &["google_drive", "dropbox", "onedrive"];
/// Cloud-LLM providers whose legacy items we look for during migration.
const LEGACY_LLM_PROVIDERS: &[&str] = &["anthropic", "openai_compatible"];

/// OAuth tokens for one managed-sync provider.
// Debug is hand-written to redact the secret (secrets_redacted_debug.rs).
#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncTokens {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
}

/// API credentials for one cloud-LLM provider.
// Debug is hand-written to redact the secret (secrets_redacted_debug.rs).
#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmSecret {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
}

/// A remembered PIN-lock book key (privacy-security.md "PIN-Locked Notes" — "remember on this
/// device"). OS-keychain protected like everything else in the vault; `key_id` lets
/// `unlock_book_with_device_credential` detect a stale entry (the book's PIN was changed/removed
/// since) before handing back a key that no longer matches the book's keycheck.
// Debug is hand-written to redact the secret (secrets_redacted_debug.rs).
#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredBookKey {
    /// Base64 32-byte key.
    pub key_b64: String,
    pub key_id: String,
}

/// The whole secret document stored in the single keychain item.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretsVault {
    #[serde(default)]
    pub sync: BTreeMap<String, SyncTokens>,
    #[serde(default)]
    pub llm: BTreeMap<String, LlmSecret>,
    /// Remembered PIN-lock keys, keyed by book id (`BookMetadata::book_id`) — desktop only today
    /// (Android has no keyring backend; `keyring` is excluded from that target in Cargo.toml, so
    /// this map is simply never populated there and Android falls back to PIN-per-session).
    #[serde(default)]
    pub pinlock: BTreeMap<String, StoredBookKey>,
}

/// Read/write access to the single vault item plus the legacy items consulted during migration.
pub trait VaultStore {
    fn get_vault(&self) -> Result<Option<String>, String>;
    fn set_vault(&mut self, value: &str) -> Result<(), String>;
    /// Read a legacy per-field item from one of the old services. Returns `None` for missing items.
    fn get_legacy(&self, service: &str, account: &str) -> Result<Option<String>, String>;
    /// Delete a legacy per-field item; a missing item is treated as success.
    fn delete_legacy(&mut self, service: &str, account: &str) -> Result<(), String>;
}

/// Vault backed by the OS keychain — except on Android, where `keyring` has no backend
/// (see the Cargo.toml target split): there the vault lives in process memory only, so
/// credentials last for the app session and are re-entered on the next launch.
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

/// Session-only vault storage for Android. Legacy per-field items never existed on Android
/// (this target shipped after the vault migration), so the legacy accessors are inert.
#[cfg(target_os = "android")]
static IN_MEMORY_VAULT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

#[cfg(target_os = "android")]
impl VaultStore for KeyringVaultStore {
    fn get_vault(&self) -> Result<Option<String>, String> {
        Ok(IN_MEMORY_VAULT.lock().unwrap().clone())
    }

    fn set_vault(&mut self, value: &str) -> Result<(), String> {
        *IN_MEMORY_VAULT.lock().unwrap() = Some(value.to_string());
        Ok(())
    }

    fn get_legacy(&self, _service: &str, _account: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn delete_legacy(&mut self, _service: &str, _account: &str) -> Result<(), String> {
        Ok(())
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

fn legacy_sync_keychain_service() -> &'static str {
    if cfg!(debug_assertions) {
        LEGACY_DEVELOPMENT_SYNC_KEYCHAIN_SERVICE
    } else {
        LEGACY_SYNC_KEYCHAIN_SERVICE
    }
}

fn account(provider: &str, field: &str) -> String {
    format!("{provider}:{field}")
}

fn trimmed(secret: Option<String>) -> Option<String> {
    secret
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Load the vault, migrating any legacy per-field items on the first post-update launch.
///
/// Reads exactly one item (the vault) on the hot path. When the vault item is absent we sweep the
/// legacy items: if any secret is found we build the vault, persist it, and delete the legacy items
/// so the migration runs only once. Sweeping missing legacy items is free — a non-existent keychain
/// item never prompts.
fn load_vault(store: &mut impl VaultStore) -> Result<SecretsVault, String> {
    if let Some(raw) = store.get_vault()? {
        return parse_vault(&raw);
    }
    let migration = migrate_legacy(store);
    if migration.migrated_any {
        save_vault(store, &migration.vault)?;
        delete_migrated_legacy(store, &migration.unreadable_legacy_items);
    }
    Ok(migration.vault)
}

fn parse_vault(raw: &str) -> Result<SecretsVault, String> {
    serde_json::from_str(raw).map_err(|e| format!("parse secrets vault: {e}"))
}

/// Persist the vault as the single keychain item.
fn save_vault(store: &mut impl VaultStore, vault: &SecretsVault) -> Result<(), String> {
    let raw = serde_json::to_string(vault).map_err(|e| format!("serialize secrets vault: {e}"))?;
    store.set_vault(&raw)
}

/// Outcome of sweeping the legacy per-field items.
struct LegacyMigration {
    vault: SecretsVault,
    migrated_any: bool,
    /// `(service, account)` pairs whose read failed (denied/cancelled prompt, keychain error). They
    /// are skipped rather than aborting the whole load, and never deleted: the item may still hold
    /// the user's only copy of that secret.
    unreadable_legacy_items: Vec<(String, String)>,
}

/// Read one legacy item, recording (not propagating) a failed read so one bad item cannot block
/// every other secret from loading.
fn read_legacy_item_or_record_unreadable(
    store: &impl VaultStore,
    service: &str,
    account: &str,
    unreadable_legacy_items: &mut Vec<(String, String)>,
) -> Option<String> {
    match store.get_legacy(service, account) {
        Ok(value) => trimmed(value),
        Err(error) => {
            tracing::warn!(service, account, %error, "secrets: skipping unreadable legacy keychain item");
            unreadable_legacy_items.push((service.to_string(), account.to_string()));
            None
        }
    }
}

fn migrate_legacy(store: &impl VaultStore) -> LegacyMigration {
    let mut vault = SecretsVault::default();
    let mut migrated_any = false;
    let mut unreadable_legacy_items = Vec::new();

    let sync_service = legacy_sync_keychain_service();
    for &provider in LEGACY_SYNC_PROVIDERS {
        let access = read_legacy_item_or_record_unreadable(
            store,
            sync_service,
            &account(provider, ACCESS_TOKEN_FIELD),
            &mut unreadable_legacy_items,
        );
        let refresh = read_legacy_item_or_record_unreadable(
            store,
            sync_service,
            &account(provider, REFRESH_TOKEN_FIELD),
            &mut unreadable_legacy_items,
        );
        if access.is_some() || refresh.is_some() {
            vault.sync.insert(
                provider.to_string(),
                SyncTokens {
                    access_token: access,
                    refresh_token: refresh,
                },
            );
            migrated_any = true;
        }
    }

    for &provider in LEGACY_LLM_PROVIDERS {
        let api_key = read_legacy_item_or_record_unreadable(
            store,
            LEGACY_LLM_KEYCHAIN_SERVICE,
            &account(provider, API_KEY_FIELD),
            &mut unreadable_legacy_items,
        );
        let base_url = read_legacy_item_or_record_unreadable(
            store,
            LEGACY_LLM_KEYCHAIN_SERVICE,
            &account(provider, BASE_URL_FIELD),
            &mut unreadable_legacy_items,
        );
        if api_key.is_some() || base_url.is_some() {
            vault
                .llm
                .insert(provider.to_string(), LlmSecret { api_key, base_url });
            migrated_any = true;
        }
    }

    LegacyMigration {
        vault,
        migrated_any,
        unreadable_legacy_items,
    }
}

/// Delete the legacy items once their contents live in the persisted vault.
///
/// Best effort: the vault item is already written, so later launches read it and never sweep the
/// legacy items again; failing the whole load over a leftover item would lock the user out of
/// secrets that were saved successfully.
fn delete_migrated_legacy(
    store: &mut impl VaultStore,
    unreadable_legacy_items: &[(String, String)],
) {
    let mut legacy_items: Vec<(&str, String)> = Vec::new();
    let sync_service = legacy_sync_keychain_service();
    for &provider in LEGACY_SYNC_PROVIDERS {
        for field in [
            ACCESS_TOKEN_FIELD,
            REFRESH_TOKEN_FIELD,
            OAUTH_STATE_FIELD,
            CODE_VERIFIER_FIELD,
        ] {
            legacy_items.push((sync_service, account(provider, field)));
        }
    }
    for &provider in LEGACY_LLM_PROVIDERS {
        for field in [API_KEY_FIELD, BASE_URL_FIELD] {
            legacy_items.push((LEGACY_LLM_KEYCHAIN_SERVICE, account(provider, field)));
        }
    }
    for (service, account) in legacy_items {
        let was_unreadable =
            unreadable_legacy_items
                .iter()
                .any(|(skipped_service, skipped_account)| {
                    skipped_service == service && *skipped_account == account
                });
        if was_unreadable {
            continue;
        }
        if let Err(error) = store.delete_legacy(service, &account) {
            tracing::warn!(
                service,
                account = %account,
                %error,
                "secrets: could not delete migrated legacy keychain item"
            );
        }
    }
}

/// Process-lifetime in-memory mirror of the single vault item, plus every accessor the command
/// layer uses to reach a secret.
///
/// Why cache: macOS attaches its "Always Allow" decision per keychain item but still charges one
/// *read* per access, so constructing a fresh [`KeyringVaultStore`] in every command that needs a
/// secret produced a burst of keychain prompts at launch (PIN-lock status, then each sync provider,
/// then each LLM provider). The first access of the process loads the document once; every later
/// read is served from memory, and writes keep the cache in step so a write is immediately visible
/// without another read.
///
/// Why keeping plaintext secrets in process memory for the whole session is not a downgrade: the
/// vault's contents already flow through command memory unencrypted (OAuth tokens go to the sync
/// HTTP client, API keys to the LLM client, and the remembered book key to the in-memory PIN
/// session), so holding the parsed document costs no additional exposure.
///
/// A failed load is cached too. Without that, a denied or cancelled keychain prompt (or a corrupt
/// vault item) was retried on every secret read, so each sync pass and each LLM call prompted again.
/// Only an explicit user action retries: every write (saving or clearing LLM credentials, finishing
/// a sync connect, remembering or forgetting a PIN key) goes through [`Self::update`], which drops
/// the cached failure and loads again; actions whose first step is a read (saving LLM settings,
/// a connection test) call [`Self::forget_cached_load_failure`] first.
#[derive(Default)]
pub struct CachedSecretsVault {
    /// `None` until the first access loads (and possibly migrates) the vault item.
    cached_vault: Option<SecretsVault>,
    /// The error from this session's failed load, served to every read until a write retries.
    cached_load_failure: Option<String>,
}

impl CachedSecretsVault {
    /// The vault, loaded through `store` on first access and served from memory afterwards.
    fn vault(&mut self, store: &mut impl VaultStore) -> Result<&SecretsVault, String> {
        if let Some(failure) = &self.cached_load_failure {
            return Err(format!(
                "{failure} (the keychain could not be read earlier this session; save the \
                 credentials again or reconnect to retry)"
            ));
        }
        if self.cached_vault.is_none() {
            match load_vault(store) {
                Ok(vault) => self.cached_vault = Some(vault),
                Err(error) => {
                    self.cached_load_failure = Some(error.clone());
                    return Err(error);
                }
            }
        }
        Ok(self
            .cached_vault
            .as_ref()
            .expect("cached vault was just populated"))
    }

    /// Let the next access load the vault again after a failed load. Called at the start of an
    /// explicit user action (saving credentials, testing a connection): the action's own first
    /// step is a read, so without this the cached failure answered it before any retry happened.
    pub fn forget_cached_load_failure(&mut self) {
        self.cached_load_failure = None;
    }

    /// Apply `mutate` to a copy of the vault and persist it when it reports a change.
    ///
    /// The store write happens first and the cache is replaced only once it succeeded: a failed
    /// keychain write must not leave the cache serving a value that was never persisted.
    fn update(
        &mut self,
        store: &mut impl VaultStore,
        mutate: impl FnOnce(&mut SecretsVault) -> bool,
    ) -> Result<(), String> {
        // A write is an explicit user action, so it is the one place a cached load failure is
        // retried. A load that fails again aborts the write: persisting a mutation of an empty
        // stand-in would overwrite every secret already in the keychain item.
        self.forget_cached_load_failure();
        let mut vault = self.vault(store)?.clone();
        if mutate(&mut vault) {
            save_vault(store, &vault)?;
            self.cached_vault = Some(vault);
        }
        Ok(())
    }

    /// Read one provider's sync tokens. `None` means no tokens are stored for that provider.
    pub fn read_sync_tokens(
        &mut self,
        store: &mut impl VaultStore,
        provider: &str,
    ) -> Result<Option<SyncTokens>, String> {
        Ok(self.vault(store)?.sync.get(provider).cloned())
    }

    /// Replace one provider's sync tokens.
    pub fn write_sync_tokens(
        &mut self,
        store: &mut impl VaultStore,
        provider: &str,
        tokens: SyncTokens,
    ) -> Result<(), String> {
        self.update(store, |vault| {
            vault.sync.insert(provider.to_string(), tokens);
            true
        })
    }

    /// Remove one provider's sync tokens (and sweep any lingering legacy sync items for it).
    pub fn delete_sync_tokens(
        &mut self,
        store: &mut impl VaultStore,
        provider: &str,
    ) -> Result<(), String> {
        self.update(store, |vault| vault.sync.remove(provider).is_some())?;
        let sync_service = legacy_sync_keychain_service();
        for field in [
            ACCESS_TOKEN_FIELD,
            REFRESH_TOKEN_FIELD,
            OAUTH_STATE_FIELD,
            CODE_VERIFIER_FIELD,
        ] {
            store.delete_legacy(sync_service, &account(provider, field))?;
        }
        Ok(())
    }

    /// Read one provider's LLM secret. `None` means nothing is stored for that provider.
    pub fn read_llm_secret(
        &mut self,
        store: &mut impl VaultStore,
        provider: &str,
    ) -> Result<Option<LlmSecret>, String> {
        Ok(self.vault(store)?.llm.get(provider).cloned())
    }

    /// Replace one provider's LLM secret.
    pub fn write_llm_secret(
        &mut self,
        store: &mut impl VaultStore,
        provider: &str,
        secret: LlmSecret,
    ) -> Result<(), String> {
        self.update(store, |vault| {
            vault.llm.insert(provider.to_string(), secret);
            true
        })
    }

    /// Remove one provider's LLM secret.
    pub fn delete_llm_secret(
        &mut self,
        store: &mut impl VaultStore,
        provider: &str,
    ) -> Result<(), String> {
        self.update(store, |vault| vault.llm.remove(provider).is_some())
    }

    /// Read a remembered PIN-lock key for `book_id`. `None` means nothing is remembered here.
    pub fn read_pinlock_key(
        &mut self,
        store: &mut impl VaultStore,
        book_id: &str,
    ) -> Result<Option<StoredBookKey>, String> {
        Ok(self.vault(store)?.pinlock.get(book_id).cloned())
    }

    /// Remember a PIN-lock key for `book_id` (the "remember on this device" option).
    pub fn write_pinlock_key(
        &mut self,
        store: &mut impl VaultStore,
        book_id: &str,
        key: StoredBookKey,
    ) -> Result<(), String> {
        self.update(store, |vault| {
            vault.pinlock.insert(book_id.to_string(), key);
            true
        })
    }

    /// Forget a remembered PIN-lock key for `book_id` (PIN changed/removed, or the user opted out).
    pub fn delete_pinlock_key(
        &mut self,
        store: &mut impl VaultStore,
        book_id: &str,
    ) -> Result<(), String> {
        self.update(store, |vault| vault.pinlock.remove(book_id).is_some())
    }
}

#[cfg(test)]
#[path = "secrets_test_support.rs"]
pub(crate) mod test_support;

#[cfg(test)]
#[path = "secrets_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "secrets_tests_load_failure.rs"]
mod tests_load_failure;
