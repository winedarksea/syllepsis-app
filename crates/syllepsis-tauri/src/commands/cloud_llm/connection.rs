//! Model-list requests: the connection test (draft or saved credentials) and the model picker.
//! They consume no LLM tokens.

use reqwest::blocking::Client;
use serde_json::Value;

use crate::secrets::VaultStore;

use super::config::{ANTHROPIC_MODELS_URL, ANTHROPIC_VERSION, CONNECTION_TEST_TIMEOUT};
use super::credentials::{
    credentials_for, credentials_with_draft_overrides, CloudLlmCredentials, CloudLlmStateHandles,
};
use super::endpoint_policy::{build_cloud_llm_http_client, validate_openai_compatible_base_url};
use super::generation::{openai_models_url, truncate_for_error};
use super::{
    descriptor_for, CloudLlmAuthenticationStatus, CloudLlmConnectionTestResult, CloudLlmModel,
    CloudLlmProviderSettings,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CloudLlmConnectionTestRequest {
    pub(super) url: String,
    pub(super) headers: Vec<(String, String)>,
}

struct CloudLlmConnectionTestResponse {
    status: reqwest::StatusCode,
    body: String,
}

/// Validate draft or saved credentials. Never touches the credential or model caches: the caller
/// decides whether the result describes saved settings.
pub(super) fn test_connection(
    handles: &CloudLlmStateHandles,
    store: &mut impl VaultStore,
    settings: &CloudLlmProviderSettings,
) -> Result<CloudLlmConnectionTestResult, String> {
    let descriptor = descriptor_for(&settings.provider)?;
    let credentials = credentials_with_draft_overrides(handles, store, settings)?;
    let request = build_connection_test_request(&settings.provider, &credentials)?;
    let client = build_cloud_llm_http_client(CONNECTION_TEST_TIMEOUT, "LLM connection-test")?;
    let models = fetch_models(&client, &request, &descriptor.display_name)?;
    let authentication_status = determine_authentication_status(&client, &request, &credentials);
    Ok(CloudLlmConnectionTestResult {
        provider: descriptor.provider,
        display_name: descriptor.display_name,
        model_count: models.len(),
        models,
        authentication_status,
    })
}

pub(super) fn list_provider_models(
    handles: &CloudLlmStateHandles,
    store: &mut impl VaultStore,
    provider: &str,
) -> Result<Vec<CloudLlmModel>, String> {
    let descriptor = descriptor_for(provider)?;
    let credentials = credentials_for(handles, store, provider)?;
    let request = build_connection_test_request(provider, &credentials)?;
    let client = build_cloud_llm_http_client(CONNECTION_TEST_TIMEOUT, "LLM model-list")?;
    fetch_models(&client, &request, &descriptor.display_name)
}

fn fetch_models(
    client: &Client,
    request: &CloudLlmConnectionTestRequest,
    display_name: &str,
) -> Result<Vec<CloudLlmModel>, String> {
    let response = send_connection_test_request(client, request)
        .map_err(|e| format!("connect to {display_name}: {e}"))?;
    if !response.status.is_success() {
        return Err(format!(
            "{display_name} returned HTTP {}: {}",
            response.status.as_u16(),
            truncate_for_error(&response.body)
        ));
    }
    let json: Value = serde_json::from_str(&response.body)
        .map_err(|e| format!("parse {display_name} model-list response JSON: {e}"))?;
    parse_models(display_name, &json)
}

pub(super) fn build_connection_test_request(
    provider: &str,
    credentials: &CloudLlmCredentials,
) -> Result<CloudLlmConnectionTestRequest, String> {
    match provider {
        "anthropic" => {
            let api_key = credentials
                .api_key
                .as_ref()
                .ok_or_else(|| "Anthropic API key is not configured".to_string())?;
            Ok(CloudLlmConnectionTestRequest {
                url: ANTHROPIC_MODELS_URL.to_string(),
                headers: vec![
                    ("x-api-key".to_string(), api_key.clone()),
                    (
                        "anthropic-version".to_string(),
                        ANTHROPIC_VERSION.to_string(),
                    ),
                ],
            })
        }
        "openai_compatible" => {
            let base_url = credentials
                .base_url
                .as_ref()
                .ok_or_else(|| "OpenAI-compatible base URL is not configured".to_string())?;
            validate_openai_compatible_base_url(base_url)?;
            let mut headers = Vec::new();
            if let Some(api_key) = &credentials.api_key {
                headers.push(("authorization".to_string(), format!("Bearer {api_key}")));
            }
            Ok(CloudLlmConnectionTestRequest {
                url: openai_models_url(base_url)?,
                headers,
            })
        }
        provider => Err(format!("unknown cloud LLM provider: {provider}")),
    }
}

pub(super) fn parse_models(
    display_name: &str,
    response: &Value,
) -> Result<Vec<CloudLlmModel>, String> {
    let data = response
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            format!("{display_name} model-list response did not include a data array")
        })?;
    Ok(data
        .iter()
        .filter_map(|model| {
            model
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(|id| CloudLlmModel { id: id.to_string() })
        })
        .collect())
}

fn send_connection_test_request(
    client: &Client,
    request: &CloudLlmConnectionTestRequest,
) -> Result<CloudLlmConnectionTestResponse, String> {
    let mut builder = client.get(&request.url);
    for (header, value) in &request.headers {
        builder = builder.header(header, value);
    }
    let response = builder.send().map_err(|e| e.to_string())?;
    let status = response.status();
    let body = response.text().map_err(|e| e.to_string())?;
    Ok(CloudLlmConnectionTestResponse { status, body })
}

/// Repeat the request without the key: a 401/403 proves the key was what got us in.
fn determine_authentication_status(
    client: &Client,
    authenticated_request: &CloudLlmConnectionTestRequest,
    credentials: &CloudLlmCredentials,
) -> CloudLlmAuthenticationStatus {
    if credentials.api_key.is_none() {
        return CloudLlmAuthenticationStatus::NotTested;
    }
    let unauthenticated_request = CloudLlmConnectionTestRequest {
        url: authenticated_request.url.clone(),
        headers: authenticated_request
            .headers
            .iter()
            .filter(|(header, _)| header != "authorization" && header != "x-api-key")
            .cloned()
            .collect(),
    };
    match send_connection_test_request(client, &unauthenticated_request) {
        Ok(response) => classify_unauthenticated_response(response.status, &response.body),
        Err(_) => CloudLlmAuthenticationStatus::Inconclusive,
    }
}

pub(super) fn classify_unauthenticated_response(
    status: reqwest::StatusCode,
    body: &str,
) -> CloudLlmAuthenticationStatus {
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return CloudLlmAuthenticationStatus::Verified;
    }
    if status.is_success()
        && serde_json::from_str::<Value>(body)
            .ok()
            .and_then(|json| json.get("data").and_then(Value::as_array).cloned())
            .is_some()
    {
        return CloudLlmAuthenticationStatus::NotRequired;
    }
    CloudLlmAuthenticationStatus::Inconclusive
}
