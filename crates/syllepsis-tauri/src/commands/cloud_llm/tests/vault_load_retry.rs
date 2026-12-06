//! A keychain read denied earlier in the session is retried by the user's explicit actions
//! (saving credentials, testing a connection), not only by a raw vault write.

use super::*;
use crate::commands::cloud_llm::connection::test_connection;
use crate::commands::cloud_llm::credentials::{credentials_for, save_settings_and_refresh_caches};
use crate::commands::cloud_llm::CloudLlmProviderSettings;

fn anthropic_key_settings(api_key: &str) -> CloudLlmProviderSettings {
    CloudLlmProviderSettings {
        provider: "anthropic".to_string(),
        api_key: Some(api_key.to_string()),
        base_url: None,
    }
}

#[test]
fn resaving_credentials_retries_a_cached_keychain_failure() {
    let mut store = MemoryVaultStore::default();
    seed_llm_secret(
        &mut store,
        "openai_compatible",
        llm_secret(Some("keep-me"), Some("http://localhost:8080/v1")),
    );
    let handles = cold_handles();
    store.fail_vault_reads("user denied keychain access");

    save_settings_and_refresh_caches(&handles, &mut store, anthropic_key_settings("sk-first"))
        .unwrap_err();

    // The user allows access in Keychain Access and clicks Save again.
    store.allow_vault_reads();
    save_settings_and_refresh_caches(&handles, &mut store, anthropic_key_settings("sk-new"))
        .unwrap();

    let credentials = credentials_for(&handles, &mut store, "anthropic").unwrap();
    assert_eq!(credentials.api_key.as_deref(), Some("sk-new"));
    // The retry loaded the real document, so the other provider's secret survived the write.
    let other = credentials_for(&handles, &mut store, "openai_compatible").unwrap();
    assert_eq!(other.api_key.as_deref(), Some("keep-me"));
}

#[test]
fn connection_test_with_saved_values_retries_a_cached_keychain_failure() {
    let mut store = MemoryVaultStore::default();
    let base_url = spawn_loopback_model_list_server();
    seed_llm_secret(
        &mut store,
        "openai_compatible",
        llm_secret(Some("sk-saved"), Some(&base_url)),
    );
    let handles = cold_handles();
    store.fail_vault_reads("user denied keychain access");
    credentials_for(&handles, &mut store, "openai_compatible").unwrap_err();

    store.allow_vault_reads();
    let saved_values_only = CloudLlmProviderSettings {
        provider: "openai_compatible".to_string(),
        api_key: None,
        base_url: None,
    };
    let result = test_connection(&handles, &mut store, &saved_values_only).unwrap();

    assert_eq!(result.model_count, 1);
}
