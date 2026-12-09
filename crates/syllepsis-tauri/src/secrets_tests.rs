use super::test_support::MemoryVaultStore;
use super::*;

fn dropbox_tokens() -> SyncTokens {
    SyncTokens {
        access_token: Some("access".to_string()),
        refresh_token: Some("refresh".to_string()),
        access_token_expires_at_unix_seconds: None,
    }
}

#[test]
fn vault_round_trips_sync_and_llm_secrets() {
    let mut store = MemoryVaultStore::default();
    let mut vault = CachedSecretsVault::default();
    vault
        .write_sync_tokens(&mut store, "dropbox", dropbox_tokens())
        .unwrap();
    vault
        .write_llm_secret(
            &mut store,
            "anthropic",
            LlmSecret {
                api_key: Some("sk-ant".to_string()),
                base_url: None,
            },
        )
        .unwrap();

    let tokens = vault
        .read_sync_tokens(&mut store, "dropbox")
        .unwrap()
        .unwrap();
    assert_eq!(tokens.access_token.as_deref(), Some("access"));
    assert_eq!(tokens.refresh_token.as_deref(), Some("refresh"));
    let secret = vault
        .read_llm_secret(&mut store, "anthropic")
        .unwrap()
        .unwrap();
    assert_eq!(secret.api_key.as_deref(), Some("sk-ant"));
    assert!(vault
        .read_llm_secret(&mut store, "openai_compatible")
        .unwrap()
        .is_none());
}

#[test]
fn cold_read_touches_vault_item_exactly_once() {
    let mut store = MemoryVaultStore::default();
    let mut vault = CachedSecretsVault::default();
    let before = store.vault_get_count();

    vault.read_sync_tokens(&mut store, "dropbox").unwrap();

    assert_eq!(store.vault_get_count() - before, 1);
}

#[test]
fn cached_vault_serves_repeated_reads_without_touching_the_store_again() {
    let mut store = MemoryVaultStore::default();
    let mut seed = CachedSecretsVault::default();
    seed.write_sync_tokens(&mut store, "dropbox", dropbox_tokens())
        .unwrap();
    let mut vault = CachedSecretsVault::default();

    let before = store.vault_get_count();
    for _ in 0..5 {
        vault.read_sync_tokens(&mut store, "dropbox").unwrap();
        vault.read_llm_secret(&mut store, "anthropic").unwrap();
        vault.read_pinlock_key(&mut store, "book-1").unwrap();
    }

    // Reads across all three secret families share the one cached document.
    assert_eq!(store.vault_get_count() - before, 1);
}

#[test]
fn write_is_visible_to_a_later_read_without_an_extra_store_get() {
    let mut store = MemoryVaultStore::default();
    let mut vault = CachedSecretsVault::default();
    vault.read_sync_tokens(&mut store, "dropbox").unwrap();

    vault
        .write_sync_tokens(&mut store, "dropbox", dropbox_tokens())
        .unwrap();
    let after_write = store.vault_get_count();
    let tokens = vault
        .read_sync_tokens(&mut store, "dropbox")
        .unwrap()
        .unwrap();

    assert_eq!(tokens.access_token.as_deref(), Some("access"));
    assert_eq!(store.vault_get_count(), after_write);
}

#[test]
fn failed_store_write_does_not_poison_the_cache() {
    let mut store = MemoryVaultStore::default();
    let mut vault = CachedSecretsVault::default();
    vault
        .write_llm_secret(
            &mut store,
            "anthropic",
            LlmSecret {
                api_key: Some("sk-original".to_string()),
                base_url: None,
            },
        )
        .unwrap();
    store.fail_vault_writes("keychain access denied");

    let error = vault
        .write_llm_secret(
            &mut store,
            "anthropic",
            LlmSecret {
                api_key: Some("sk-rejected".to_string()),
                base_url: None,
            },
        )
        .unwrap_err();

    assert_eq!(error, "keychain access denied");
    // The rejected value never reached the keychain, so it must not be served from memory either.
    let secret = vault
        .read_llm_secret(&mut store, "anthropic")
        .unwrap()
        .unwrap();
    assert_eq!(secret.api_key.as_deref(), Some("sk-original"));
}

#[test]
fn migration_builds_vault_from_legacy_items_and_deletes_them() {
    let mut store = MemoryVaultStore::default();
    let sync_service = legacy_sync_keychain_service();
    store.seed_legacy(
        sync_service,
        &account("dropbox", ACCESS_TOKEN_FIELD),
        "access",
    );
    store.seed_legacy(
        sync_service,
        &account("dropbox", REFRESH_TOKEN_FIELD),
        "refresh",
    );
    store.seed_legacy(
        LEGACY_LLM_KEYCHAIN_SERVICE,
        &account("openai_compatible", BASE_URL_FIELD),
        "https://example.test/v1",
    );

    let vault = load_vault(&mut store).unwrap();

    assert_eq!(
        vault.sync.get("dropbox").unwrap().access_token.as_deref(),
        Some("access")
    );
    assert_eq!(
        vault.sync.get("dropbox").unwrap().refresh_token.as_deref(),
        Some("refresh")
    );
    assert_eq!(
        vault
            .llm
            .get("openai_compatible")
            .unwrap()
            .base_url
            .as_deref(),
        Some("https://example.test/v1")
    );
    // Legacy items are removed once migrated, and the migration does not run again.
    assert_eq!(store.legacy_len(), 0);
    assert!(store.get_vault().unwrap().is_some());
}

#[test]
fn absent_vault_with_no_legacy_items_yields_empty_vault_without_writing() {
    let mut store = MemoryVaultStore::default();

    let vault = load_vault(&mut store).unwrap();

    assert_eq!(vault, SecretsVault::default());
    // No secret was found, so no item is created — nothing to prompt for.
    assert!(store.get_vault().unwrap().is_none());
}

#[test]
fn pinlock_key_round_trips_and_deletes() {
    let mut store = MemoryVaultStore::default();
    let mut vault = CachedSecretsVault::default();
    assert!(vault
        .read_pinlock_key(&mut store, "book-1")
        .unwrap()
        .is_none());

    vault
        .write_pinlock_key(
            &mut store,
            "book-1",
            StoredBookKey {
                key_b64: "base64key".to_string(),
                key_id: "abcd1234".to_string(),
            },
        )
        .unwrap();
    let stored = vault
        .read_pinlock_key(&mut store, "book-1")
        .unwrap()
        .unwrap();
    assert_eq!(stored.key_id, "abcd1234");

    vault.delete_pinlock_key(&mut store, "book-1").unwrap();
    assert!(vault
        .read_pinlock_key(&mut store, "book-1")
        .unwrap()
        .is_none());
}

#[test]
fn delete_sync_tokens_removes_provider_entry() {
    let mut store = MemoryVaultStore::default();
    let mut vault = CachedSecretsVault::default();
    vault
        .write_sync_tokens(&mut store, "dropbox", dropbox_tokens())
        .unwrap();

    vault.delete_sync_tokens(&mut store, "dropbox").unwrap();

    // A fresh cache proves the removal reached the store, not just the cached copy.
    assert!(CachedSecretsVault::default()
        .read_sync_tokens(&mut store, "dropbox")
        .unwrap()
        .is_none());
}
