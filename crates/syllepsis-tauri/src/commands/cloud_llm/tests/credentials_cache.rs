//! The per-provider credential/model caches mirror only saved settings.

use super::*;
use crate::commands::cloud_llm::credentials::{
    cached_cloud_models, credentials_for, credentials_with_draft_overrides, provider_is_configured,
    save_settings_and_refresh_caches,
};
use crate::commands::cloud_llm::{
    test_connection_and_cache_saved_models, CloudLlmProviderSettings,
};

#[test]
fn provider_readiness_matches_required_credential_fields() {
    let handles = cold_handles();
    let mut store = MemoryVaultStore::default();
    assert!(!provider_is_configured(&handles, &mut store, "anthropic").unwrap());
    assert!(!provider_is_configured(&handles, &mut store, "openai_compatible").unwrap());

    let handles = cold_handles();
    seed_llm_secret(&mut store, "anthropic", llm_secret(Some("sk-secret"), None));
    seed_llm_secret(
        &mut store,
        "openai_compatible",
        llm_secret(None, Some("http://localhost:8080/v1")),
    );

    assert!(provider_is_configured(&handles, &mut store, "anthropic").unwrap());
    assert!(provider_is_configured(&handles, &mut store, "openai_compatible").unwrap());
}

#[test]
fn repeated_credential_reads_touch_the_vault_store_at_most_once() {
    let handles = cold_handles();
    let mut store = MemoryVaultStore::default();
    seed_llm_secret(&mut store, "anthropic", llm_secret(Some("sk-secret"), None));
    seed_llm_secret(
        &mut store,
        "openai_compatible",
        llm_secret(None, Some("http://localhost:8080/v1")),
    );
    let reads_before = store.vault_get_count();

    for _ in 0..3 {
        // Evict the per-provider credential cache each round: it is the *vault* cache that has to
        // keep the OS keychain (and its prompt) out of the loop.
        handles.credentials.lock().unwrap().clear();
        assert_eq!(
            credentials_for(&handles, &mut store, "anthropic")
                .unwrap()
                .api_key
                .as_deref(),
            Some("sk-secret")
        );
        assert!(provider_is_configured(&handles, &mut store, "openai_compatible").unwrap());
    }

    assert_eq!(store.vault_get_count() - reads_before, 1);
}

#[test]
fn saved_settings_are_visible_to_the_next_credential_read_without_another_store_get() {
    let handles = cold_handles();
    let mut store = MemoryVaultStore::default();
    save_settings_and_refresh_caches(
        &handles,
        &mut store,
        CloudLlmProviderSettings {
            provider: "anthropic".to_string(),
            api_key: Some("sk-fresh".to_string()),
            base_url: None,
        },
    )
    .unwrap();
    let reads_after_save = store.vault_get_count();

    let credentials = credentials_for(&handles, &mut store, "anthropic").unwrap();

    assert_eq!(credentials.api_key.as_deref(), Some("sk-fresh"));
    assert_eq!(store.vault_get_count(), reads_after_save);
}

#[test]
fn saving_one_field_on_a_cold_cache_keeps_the_other_saved_field() {
    let handles = cold_handles();
    let mut store = MemoryVaultStore::default();
    seed_llm_secret(
        &mut store,
        "openai_compatible",
        llm_secret(Some("sk-old"), Some("http://localhost:8080/v1")),
    );

    save_settings_and_refresh_caches(
        &handles,
        &mut store,
        CloudLlmProviderSettings {
            provider: "openai_compatible".to_string(),
            api_key: Some("sk-new".to_string()),
            base_url: None,
        },
    )
    .unwrap();

    let credentials = credentials_for(&handles, &mut store, "openai_compatible").unwrap();
    assert_eq!(credentials.api_key.as_deref(), Some("sk-new"));
    assert_eq!(
        credentials.base_url.as_deref(),
        Some("http://localhost:8080/v1")
    );
}

#[test]
fn draft_overrides_do_not_mutate_stored_credentials() {
    let handles = cold_handles();
    let mut store = MemoryVaultStore::default();
    seed_llm_secret(
        &mut store,
        "openai_compatible",
        llm_secret(None, Some("https://stored.example/v1")),
    );

    let credentials = credentials_with_draft_overrides(
        &handles,
        &mut store,
        &CloudLlmProviderSettings {
            provider: "openai_compatible".to_string(),
            api_key: Some(" draft-key ".to_string()),
            base_url: Some(" https://draft.example/v1 ".to_string()),
        },
    )
    .unwrap();

    assert_eq!(credentials.api_key.as_deref(), Some("draft-key"));
    assert_eq!(
        credentials.base_url.as_deref(),
        Some("https://draft.example/v1")
    );
    let stored = CachedSecretsVault::default()
        .read_llm_secret(&mut store, "openai_compatible")
        .unwrap()
        .unwrap();
    assert_eq!(
        stored.base_url.as_deref(),
        Some("https://stored.example/v1")
    );
}

#[test]
fn connection_test_with_a_draft_base_url_never_writes_the_caches() {
    let handles = cold_handles();
    let mut store = MemoryVaultStore::default();
    seed_llm_secret(
        &mut store,
        "openai_compatible",
        llm_secret(Some("sk-saved"), Some("https://saved.example/v1")),
    );
    let draft_base_url = spawn_loopback_model_list_server();

    let result = test_connection_and_cache_saved_models(
        &handles,
        &mut store,
        &CloudLlmProviderSettings {
            provider: "openai_compatible".to_string(),
            api_key: None,
            base_url: Some(draft_base_url),
        },
    )
    .unwrap();

    assert_eq!(result.model_count, 1);
    assert!(handles.credentials.lock().unwrap().is_empty());
    assert!(cached_cloud_models(&handles, "openai_compatible").is_none());
    // Later Summarize/Rewrite calls still go to the saved host.
    assert_eq!(
        credentials_for(&handles, &mut store, "openai_compatible")
            .unwrap()
            .base_url
            .as_deref(),
        Some("https://saved.example/v1")
    );
}

#[test]
fn connection_test_on_saved_settings_caches_the_model_list() {
    let handles = cold_handles();
    let mut store = MemoryVaultStore::default();
    let saved_base_url = spawn_loopback_model_list_server();
    seed_llm_secret(
        &mut store,
        "openai_compatible",
        llm_secret(None, Some(&saved_base_url)),
    );

    test_connection_and_cache_saved_models(
        &handles,
        &mut store,
        &CloudLlmProviderSettings {
            provider: "openai_compatible".to_string(),
            api_key: None,
            base_url: None,
        },
    )
    .unwrap();

    let models = cached_cloud_models(&handles, "openai_compatible").unwrap();
    assert_eq!(models[0].id, "loopback-model");
    assert!(handles.credentials.lock().unwrap().is_empty());
}

#[test]
fn a_denied_vault_read_is_not_retried_by_later_credential_reads() {
    let handles = cold_handles();
    let mut store = MemoryVaultStore::default();
    store.fail_vault_reads("user denied keychain access");

    for _ in 0..3 {
        let error = credentials_for(&handles, &mut store, "anthropic").unwrap_err();
        assert!(error.contains("user denied keychain access"));
    }

    assert_eq!(store.vault_get_count(), 1);
    assert!(handles.credentials.lock().unwrap().is_empty());
}
