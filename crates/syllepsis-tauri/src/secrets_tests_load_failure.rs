//! A failed vault load is remembered for the session (no repeated keychain prompts) and retried
//! only by a write; legacy migration skips unreadable items instead of aborting.

use super::test_support::MemoryVaultStore;
use super::*;

fn anthropic_secret(api_key: &str) -> LlmSecret {
    LlmSecret {
        api_key: Some(api_key.to_string()),
        base_url: None,
    }
}

#[test]
fn failed_vault_load_is_cached_and_not_retried_by_reads() {
    let mut store = MemoryVaultStore::default();
    store.fail_vault_reads("user cancelled the keychain prompt");
    let mut vault = CachedSecretsVault::default();

    let first_error = vault.read_llm_secret(&mut store, "anthropic").unwrap_err();
    assert!(first_error.contains("user cancelled"));
    let reads_after_first_failure = store.vault_get_count();

    for _ in 0..3 {
        let error = vault.read_sync_tokens(&mut store, "dropbox").unwrap_err();
        assert!(error.contains("user cancelled"));
        assert!(error.contains("save the credentials again or reconnect"));
    }

    // Every later read is answered from the cached failure: no further keychain access (or prompt).
    assert_eq!(store.vault_get_count(), reads_after_first_failure);
}

#[test]
fn write_after_cached_failure_retries_the_load_and_keeps_existing_secrets() {
    let mut store = MemoryVaultStore::default();
    CachedSecretsVault::default()
        .write_sync_tokens(
            &mut store,
            "dropbox",
            SyncTokens {
                access_token: Some("access".to_string()),
                refresh_token: None,
                access_token_expires_at_unix_seconds: None,
            },
        )
        .unwrap();
    store.fail_vault_reads("denied");
    let mut vault = CachedSecretsVault::default();
    vault.read_llm_secret(&mut store, "anthropic").unwrap_err();

    store.allow_vault_reads();
    vault
        .write_llm_secret(&mut store, "anthropic", anthropic_secret("sk-new"))
        .unwrap();

    assert_eq!(
        vault
            .read_llm_secret(&mut store, "anthropic")
            .unwrap()
            .unwrap()
            .api_key
            .as_deref(),
        Some("sk-new")
    );
    // The retry loaded the real document before mutating it, so the other secrets survived.
    assert!(CachedSecretsVault::default()
        .read_sync_tokens(&mut store, "dropbox")
        .unwrap()
        .is_some());
}

#[test]
fn write_whose_retried_load_fails_again_does_not_overwrite_the_vault() {
    let mut store = MemoryVaultStore::default();
    CachedSecretsVault::default()
        .write_llm_secret(&mut store, "openai_compatible", anthropic_secret("keep"))
        .unwrap();
    store.fail_vault_reads("denied");
    let mut vault = CachedSecretsVault::default();

    vault
        .write_llm_secret(&mut store, "anthropic", anthropic_secret("sk-new"))
        .unwrap_err();

    store.allow_vault_reads();
    let fresh_view = CachedSecretsVault::default()
        .read_llm_secret(&mut store, "openai_compatible")
        .unwrap();
    assert_eq!(fresh_view.unwrap().api_key.as_deref(), Some("keep"));
}

#[test]
fn migration_skips_unreadable_legacy_items_and_keeps_them() {
    let mut store = MemoryVaultStore::default();
    let sync_service = legacy_sync_keychain_service();
    let unreadable_account = account("dropbox", ACCESS_TOKEN_FIELD);
    store.seed_legacy(sync_service, &unreadable_account, "access");
    store.make_legacy_unreadable(sync_service, &unreadable_account);
    store.seed_legacy(
        LEGACY_LLM_KEYCHAIN_SERVICE,
        &account("anthropic", API_KEY_FIELD),
        "sk-legacy",
    );

    let vault = load_vault(&mut store).unwrap();

    assert_eq!(
        vault.llm.get("anthropic").unwrap().api_key.as_deref(),
        Some("sk-legacy")
    );
    assert!(!vault.sync.contains_key("dropbox"));
    // The unreadable item may hold the only copy of that token, so it is left in place.
    assert!(store.has_legacy(sync_service, &unreadable_account));
    assert!(!store.has_legacy(
        LEGACY_LLM_KEYCHAIN_SERVICE,
        &account("anthropic", API_KEY_FIELD)
    ));
}

#[test]
fn failed_legacy_cleanup_does_not_fail_a_persisted_migration() {
    let mut store = MemoryVaultStore::default();
    store.seed_legacy(
        LEGACY_LLM_KEYCHAIN_SERVICE,
        &account("anthropic", API_KEY_FIELD),
        "sk-legacy",
    );
    store.fail_legacy_deletes("keychain busy");

    let vault = load_vault(&mut store).unwrap();

    assert_eq!(
        vault.llm.get("anthropic").unwrap().api_key.as_deref(),
        Some("sk-legacy")
    );
    assert!(store.get_vault().unwrap().is_some());
}
