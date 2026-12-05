//! Saving and clearing provider settings in the vault.

use super::*;
use crate::commands::cloud_llm::credentials::{clear_settings, save_settings};
use crate::commands::cloud_llm::CloudLlmProviderSettings;

fn settings(
    provider: &str,
    api_key: Option<&str>,
    base_url: Option<&str>,
) -> CloudLlmProviderSettings {
    CloudLlmProviderSettings {
        provider: provider.to_string(),
        api_key: api_key.map(str::to_string),
        base_url: base_url.map(str::to_string),
    }
}

#[test]
fn save_settings_trims_and_preserves_unspecified_fields() {
    let mut store = MemoryVaultStore::default();
    let mut vault = CachedSecretsVault::default();
    save_settings(
        &mut vault,
        &mut store,
        settings(
            "openai_compatible",
            Some("  key  "),
            Some(" http://localhost:8080/v1 "),
        ),
    )
    .unwrap();

    save_settings(
        &mut vault,
        &mut store,
        settings("openai_compatible", None, Some("")),
    )
    .unwrap();

    let secret = vault
        .read_llm_secret(&mut store, "openai_compatible")
        .unwrap()
        .unwrap();
    // The api_key is preserved (untouched by the second save), the base_url is cleared.
    assert_eq!(secret.api_key.as_deref(), Some("key"));
    assert_eq!(secret.base_url, None);
}

#[test]
fn save_settings_rejects_plain_http_to_a_public_host() {
    let mut store = MemoryVaultStore::default();
    let mut vault = CachedSecretsVault::default();

    let error = save_settings(
        &mut vault,
        &mut store,
        settings(
            "openai_compatible",
            Some("sk-secret"),
            Some("http://llm.example.com/v1"),
        ),
    )
    .unwrap_err();

    assert!(error.contains("must use https://"), "{error}");
    assert!(CachedSecretsVault::default()
        .read_llm_secret(&mut store, "openai_compatible")
        .unwrap()
        .is_none());
}

#[test]
fn clear_settings_removes_all_provider_fields() {
    let mut store = MemoryVaultStore::default();
    let mut vault = CachedSecretsVault::default();
    seed_llm_secret(&mut store, "anthropic", llm_secret(Some("sk-secret"), None));

    clear_settings(&mut vault, &mut store, "anthropic").unwrap();

    // A fresh cache proves the clear reached the store, not just the cached copy.
    assert!(CachedSecretsVault::default()
        .read_llm_secret(&mut store, "anthropic")
        .unwrap()
        .is_none());
}

#[test]
fn unknown_provider_is_rejected() {
    let mut store = MemoryVaultStore::default();
    let err = save_settings(
        &mut CachedSecretsVault::default(),
        &mut store,
        settings("not-real", Some("key"), None),
    )
    .unwrap_err();

    assert!(err.contains("unknown cloud LLM provider"));
}
