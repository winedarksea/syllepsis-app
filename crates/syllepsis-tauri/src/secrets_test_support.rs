//! In-memory vault store for tests.

use super::*;
use std::cell::Cell;
use std::collections::BTreeMap;

/// In-memory [`VaultStore`] for tests, counting vault reads so callers can assert the hot path
/// touches the keychain exactly once.
#[derive(Default)]
pub struct MemoryVaultStore {
    vault: Option<String>,
    legacy: BTreeMap<(String, String), String>,
    vault_get_count: Cell<usize>,
    vault_set_failure: Option<String>,
    vault_get_failure: Option<String>,
    unreadable_legacy_accounts: Vec<(String, String)>,
    legacy_delete_failure: Option<String>,
}

impl MemoryVaultStore {
    pub fn vault_get_count(&self) -> usize {
        self.vault_get_count.get()
    }

    /// Make every later `set_vault` fail, standing in for a denied/unavailable keychain.
    pub fn fail_vault_writes(&mut self, message: &str) {
        self.vault_set_failure = Some(message.to_string());
    }

    /// Make every later `get_vault` fail, standing in for a denied/cancelled keychain prompt.
    pub fn fail_vault_reads(&mut self, message: &str) {
        self.vault_get_failure = Some(message.to_string());
    }

    /// Let later `get_vault` calls succeed again (the user allowed access on a retry).
    pub fn allow_vault_reads(&mut self) {
        self.vault_get_failure = None;
    }

    /// Make reading one legacy item fail while the others stay readable.
    pub fn make_legacy_unreadable(&mut self, service: &str, account: &str) {
        self.unreadable_legacy_accounts
            .push((service.to_string(), account.to_string()));
    }

    /// Make every later `delete_legacy` fail.
    pub fn fail_legacy_deletes(&mut self, message: &str) {
        self.legacy_delete_failure = Some(message.to_string());
    }

    pub fn has_legacy(&self, service: &str, account: &str) -> bool {
        self.legacy
            .contains_key(&(service.to_string(), account.to_string()))
    }

    /// Seed a legacy per-field item as an older build would have written it.
    pub fn seed_legacy(&mut self, service: &str, account: &str, value: &str) {
        self.legacy.insert(
            (service.to_string(), account.to_string()),
            value.to_string(),
        );
    }

    pub fn legacy_len(&self) -> usize {
        self.legacy.len()
    }
}

impl VaultStore for MemoryVaultStore {
    fn get_vault(&self) -> Result<Option<String>, String> {
        self.vault_get_count.set(self.vault_get_count.get() + 1);
        if let Some(message) = &self.vault_get_failure {
            return Err(message.clone());
        }
        Ok(self.vault.clone())
    }

    fn set_vault(&mut self, value: &str) -> Result<(), String> {
        if let Some(message) = &self.vault_set_failure {
            return Err(message.clone());
        }
        self.vault = Some(value.to_string());
        Ok(())
    }

    fn get_legacy(&self, service: &str, account: &str) -> Result<Option<String>, String> {
        let key = (service.to_string(), account.to_string());
        if self.unreadable_legacy_accounts.contains(&key) {
            return Err(format!("legacy item {service}/{account} is unreadable"));
        }
        Ok(self
            .legacy
            .get(&(service.to_string(), account.to_string()))
            .cloned())
    }

    fn delete_legacy(&mut self, service: &str, account: &str) -> Result<(), String> {
        if let Some(message) = &self.legacy_delete_failure {
            return Err(message.clone());
        }
        self.legacy
            .remove(&(service.to_string(), account.to_string()));
        Ok(())
    }
}
