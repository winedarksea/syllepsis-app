//! Cloud LLM tests, split by topic. Shared helpers live here.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use syllepsis_core::app::llm::CloudLlmPrompt;
use syllepsis_core::llm::LlmTask;

use super::credentials::CloudLlmStateHandles;
use crate::secrets::test_support::MemoryVaultStore;
use crate::secrets::{CachedSecretsVault, LlmSecret};

mod credentials_cache;
mod endpoint_policy;
mod requests_and_parsing;
mod settings_storage;
mod vault_load_retry;

/// Fresh, cold caches (no `AppState`, so no local-AI worker is spun up).
fn cold_handles() -> CloudLlmStateHandles {
    CloudLlmStateHandles {
        vault: Arc::new(Mutex::new(CachedSecretsVault::default())),
        credentials: Arc::new(Mutex::new(HashMap::new())),
        models: Arc::new(Mutex::new(HashMap::new())),
    }
}

/// Seed a provider secret the way an earlier session would have, through a throwaway cache so a
/// cache under test still starts cold.
fn seed_llm_secret(store: &mut MemoryVaultStore, provider: &str, secret: LlmSecret) {
    CachedSecretsVault::default()
        .write_llm_secret(store, provider, secret)
        .unwrap();
}

fn llm_secret(api_key: Option<&str>, base_url: Option<&str>) -> LlmSecret {
    LlmSecret {
        api_key: api_key.map(str::to_string),
        base_url: base_url.map(str::to_string),
    }
}

fn prompt(provider: &str) -> CloudLlmPrompt {
    CloudLlmPrompt {
        target_note_id: "note-1".to_string(),
        task: LlmTask::Summarize,
        provider: provider.to_string(),
        model: "model-a".to_string(),
        system: "Follow the contract.".to_string(),
        user: "Summarize this note.".to_string(),
        output_contract: "plain_text_summary".to_string(),
        base_body_sha256: None,
        base_summary_sha256: None,
    }
}

/// A loopback HTTP server answering every request with a one-model list, for connection tests
/// that must not touch the network. Returns the base URL (`http://127.0.0.1:<port>/v1`).
fn spawn_loopback_model_list_server() -> String {
    let body = r#"{"data":[{"id":"loopback-model"}]}"#;
    spawn_loopback_server_with_fixed_response(format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    ))
}

/// A loopback HTTP server answering every request with `response` verbatim. Returns the base URL
/// (`http://127.0.0.1:<port>/v1`).
fn spawn_loopback_server_with_fixed_response(response: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut connection in listener.incoming().flatten() {
            let mut request_head = Vec::new();
            let mut byte = [0u8; 1];
            while !request_head.ends_with(b"\r\n\r\n") {
                match connection.read(&mut byte) {
                    Ok(1) => request_head.push(byte[0]),
                    _ => break,
                }
            }
            let _ = connection.write_all(response.as_bytes());
        }
    });
    format!("http://127.0.0.1:{port}/v1")
}
