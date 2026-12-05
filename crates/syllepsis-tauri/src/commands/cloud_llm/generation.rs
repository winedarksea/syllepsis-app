//! Generation requests: build the provider HTTP request, send it, and parse the reply (including
//! whether the provider cut it off at its output limit).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use syllepsis_core::app::llm::CloudLlmPrompt;

use crate::secrets::VaultStore;

use super::config::{
    ANTHROPIC_MESSAGES_URL, ANTHROPIC_VERSION, DEFAULT_MAX_TOKENS, ERROR_BODY_CHARACTER_LIMIT,
    GENERATION_TIMEOUT,
};
use super::credentials::{credentials_for, CloudLlmCredentials, CloudLlmStateHandles};
use super::endpoint_policy::{build_cloud_llm_http_client, validate_openai_compatible_base_url};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct CloudLlmHttpRequest {
    pub(super) url: String,
    pub(super) headers: Vec<(String, String)>,
    pub(super) body: Value,
}

/// A parsed provider reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CloudLlmGeneration {
    pub(super) content: String,
    /// The provider stopped at its output-token limit (Anthropic `stop_reason: "max_tokens"`,
    /// OpenAI `finish_reason: "length"`), so `content` is incomplete.
    pub(super) truncated: bool,
}

pub(super) fn execute_cloud_prompt(
    handles: &CloudLlmStateHandles,
    store: &mut impl VaultStore,
    prompt: &CloudLlmPrompt,
) -> Result<CloudLlmGeneration, String> {
    let credentials = credentials_for(handles, store, &prompt.provider)?;
    let request = build_provider_request(prompt, &credentials)?;
    let client = build_cloud_llm_http_client(GENERATION_TIMEOUT, "LLM")?;
    let mut builder = client.post(&request.url).json(&request.body);
    for (header, value) in &request.headers {
        builder = builder.header(header, value);
    }
    let response = builder
        .send()
        .map_err(|e| format!("call {} LLM provider: {e}", prompt.provider))?;
    let status = response.status();
    let body = response
        .text()
        .map_err(|e| format!("read {} LLM response: {e}", prompt.provider))?;
    if !status.is_success() {
        return Err(format!(
            "{} LLM provider returned HTTP {}: {}",
            prompt.provider,
            status.as_u16(),
            truncate_for_error(&body)
        ));
    }
    let json: Value = serde_json::from_str(&body)
        .map_err(|e| format!("parse {} LLM response JSON: {e}", prompt.provider))?;
    parse_provider_response(&prompt.provider, &json)
}

pub(super) fn build_provider_request(
    prompt: &CloudLlmPrompt,
    credentials: &CloudLlmCredentials,
) -> Result<CloudLlmHttpRequest, String> {
    match prompt.provider.as_str() {
        "anthropic" => build_anthropic_request(prompt, credentials),
        "openai_compatible" => build_openai_compatible_request(prompt, credentials),
        provider => Err(format!("unknown cloud LLM provider: {provider}")),
    }
}

fn build_anthropic_request(
    prompt: &CloudLlmPrompt,
    credentials: &CloudLlmCredentials,
) -> Result<CloudLlmHttpRequest, String> {
    let api_key = credentials
        .api_key
        .as_ref()
        .ok_or_else(|| "anthropic API key is not configured".to_string())?;
    Ok(CloudLlmHttpRequest {
        url: ANTHROPIC_MESSAGES_URL.to_string(),
        headers: vec![
            ("x-api-key".to_string(), api_key.clone()),
            (
                "anthropic-version".to_string(),
                ANTHROPIC_VERSION.to_string(),
            ),
        ],
        body: json!({
            "model": prompt.model,
            "system": prompt.system,
            "max_tokens": DEFAULT_MAX_TOKENS,
            "messages": [
                { "role": "user", "content": prompt.user }
            ]
        }),
    })
}

fn build_openai_compatible_request(
    prompt: &CloudLlmPrompt,
    credentials: &CloudLlmCredentials,
) -> Result<CloudLlmHttpRequest, String> {
    let base_url = credentials
        .base_url
        .as_ref()
        .ok_or_else(|| "OpenAI-compatible base URL is not configured".to_string())?;
    // Re-checked at request time: a URL saved by an older build never went through save validation.
    validate_openai_compatible_base_url(base_url)?;
    let mut headers = Vec::new();
    if let Some(api_key) = &credentials.api_key {
        headers.push(("authorization".to_string(), format!("Bearer {api_key}")));
    }
    Ok(CloudLlmHttpRequest {
        url: openai_chat_completions_url(base_url)?,
        headers,
        body: json!({
            "model": prompt.model,
            "messages": [
                { "role": "system", "content": prompt.system },
                { "role": "user", "content": prompt.user }
            ]
        }),
    })
}

fn openai_chat_completions_url(base_url: &str) -> Result<String, String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("OpenAI-compatible base URL is not configured".to_string());
    }
    if trimmed.ends_with("/chat/completions") {
        Ok(trimmed.to_string())
    } else {
        Ok(format!("{trimmed}/chat/completions"))
    }
}

pub(super) fn openai_models_url(base_url: &str) -> Result<String, String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("OpenAI-compatible base URL is not configured".to_string());
    }
    if let Some(api_root) = trimmed.strip_suffix("/chat/completions") {
        Ok(format!("{api_root}/models"))
    } else if trimmed.ends_with("/models") {
        Ok(trimmed.to_string())
    } else {
        Ok(format!("{trimmed}/models"))
    }
}

pub(super) fn parse_provider_response(
    provider: &str,
    response: &Value,
) -> Result<CloudLlmGeneration, String> {
    match provider {
        "anthropic" => parse_anthropic_response(response),
        "openai_compatible" => parse_openai_compatible_response(response),
        provider => Err(format!("unknown cloud LLM provider: {provider}")),
    }
}

fn parse_anthropic_response(response: &Value) -> Result<CloudLlmGeneration, String> {
    let content = response
        .get("content")
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().find_map(|item| {
                if item.get("type").and_then(Value::as_str) == Some("text") {
                    item.get("text").and_then(Value::as_str)
                } else {
                    None
                }
            })
        })
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .ok_or_else(|| "Anthropic response did not include text content".to_string())?;
    let truncated = response.get("stop_reason").and_then(Value::as_str) == Some("max_tokens");
    Ok(CloudLlmGeneration { content, truncated })
}

fn parse_openai_compatible_response(response: &Value) -> Result<CloudLlmGeneration, String> {
    let content = response
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .ok_or_else(|| "OpenAI-compatible response did not include message content".to_string())?;
    let truncated = response
        .pointer("/choices/0/finish_reason")
        .and_then(Value::as_str)
        == Some("length");
    Ok(CloudLlmGeneration { content, truncated })
}

/// Shorten a provider error body for display. Cuts on a character boundary: byte-slicing panicked
/// on multi-byte text and left the queued job stuck in Running.
pub(super) fn truncate_for_error(body: &str) -> String {
    match body.char_indices().nth(ERROR_BODY_CHARACTER_LIMIT) {
        None => body.to_string(),
        Some((cut_byte_index, _)) => format!("{}...", &body[..cut_byte_index]),
    }
}
