//! Request building and response parsing (no network).

use serde_json::json;

use super::*;
use crate::commands::cloud_llm::config::{
    ANTHROPIC_MESSAGES_URL, ANTHROPIC_MODELS_URL, ERROR_BODY_CHARACTER_LIMIT,
};
use crate::commands::cloud_llm::connection::{
    build_connection_test_request, classify_unauthenticated_response, parse_models,
};
use crate::commands::cloud_llm::credentials::CloudLlmCredentials;
use crate::commands::cloud_llm::generation::{
    build_provider_request, parse_provider_response, truncate_for_error, CloudLlmGeneration,
};
use crate::commands::cloud_llm::{
    completion_from_prompt, CloudLlmAuthenticationStatus, CloudLlmModel,
};

fn credentials(api_key: Option<&str>, base_url: Option<&str>) -> CloudLlmCredentials {
    CloudLlmCredentials {
        api_key: api_key.map(str::to_string),
        base_url: base_url.map(str::to_string),
    }
}

fn model(id: &str) -> CloudLlmModel {
    CloudLlmModel { id: id.to_string() }
}

#[test]
fn model_parser_extracts_ids_and_ignores_malformed_items() {
    let models = parse_models(
        "OpenAI-compatible",
        &json!({
            "data": [
                { "id": "gpt-5.4-mini" },
                { "object": "model" },
                { "id": "  claude-sonnet-4-6  " },
                { "id": "" }
            ]
        }),
    )
    .unwrap();

    assert_eq!(
        models,
        vec![model("gpt-5.4-mini"), model("claude-sonnet-4-6")]
    );
}

#[test]
fn model_parser_rejects_missing_data_array() {
    let err = parse_models("OpenAI-compatible", &json!({ "object": "list" })).unwrap_err();

    assert!(err.contains("did not include a data array"));
}

#[test]
fn completed_prompt_preserves_route_metadata_and_truncation_for_proposal_wrapping() {
    let completion = completion_from_prompt(
        prompt("openai_compatible"),
        CloudLlmGeneration {
            content: "done".to_string(),
            truncated: true,
        },
    );

    assert_eq!(completion.target_note_id, "note-1");
    assert_eq!(completion.task, LlmTask::Summarize);
    assert_eq!(completion.provider, "openai_compatible");
    assert_eq!(completion.model, "model-a");
    assert_eq!(completion.content, "done");
    assert!(completion.truncated);
}

#[test]
fn anthropic_request_requires_key_and_never_uses_base_url() {
    let request = build_provider_request(
        &prompt("anthropic"),
        &credentials(Some("sk-ant"), Some("http://localhost:8080/v1")),
    )
    .unwrap();

    assert_eq!(request.url, ANTHROPIC_MESSAGES_URL);
    assert!(request
        .headers
        .contains(&("x-api-key".to_string(), "sk-ant".to_string())));
    assert_eq!(request.body["model"], "model-a");
    assert_eq!(
        request.body["messages"][0]["content"],
        "Summarize this note."
    );

    let err = build_provider_request(&prompt("anthropic"), &credentials(None, None)).unwrap_err();
    assert!(err.contains("API key is not configured"));
}

#[test]
fn openai_compatible_request_supports_local_servers_without_api_key() {
    let request = build_provider_request(
        &prompt("openai_compatible"),
        &credentials(None, Some(" http://localhost:8080/v1/ ")),
    )
    .unwrap();

    assert_eq!(request.url, "http://localhost:8080/v1/chat/completions");
    assert!(request.headers.is_empty());
    assert_eq!(request.body["model"], "model-a");
    assert_eq!(request.body["messages"][0]["role"], "system");
    assert_eq!(request.body["messages"][1]["role"], "user");
}

#[test]
fn openai_compatible_request_adds_bearer_header_when_key_exists() {
    let request = build_provider_request(
        &prompt("openai_compatible"),
        &credentials(Some("sk-openai"), Some("https://example.test/v1")),
    )
    .unwrap();

    assert!(request
        .headers
        .contains(&("authorization".to_string(), "Bearer sk-openai".to_string())));
}

#[test]
fn openai_compatible_requests_refuse_plain_http_public_hosts_at_request_time() {
    let public_plain_http = credentials(Some("sk-openai"), Some("http://llm.example.com/v1"));

    let generation_error =
        build_provider_request(&prompt("openai_compatible"), &public_plain_http).unwrap_err();
    let model_list_error =
        build_connection_test_request("openai_compatible", &public_plain_http).unwrap_err();

    assert!(generation_error.contains("must use https://"));
    assert!(model_list_error.contains("must use https://"));
}

#[test]
fn connection_test_requests_model_endpoints_without_generation_bodies() {
    let anthropic =
        build_connection_test_request("anthropic", &credentials(Some("sk-ant"), None)).unwrap();
    let openai = build_connection_test_request(
        "openai_compatible",
        &credentials(
            Some("sk-openai"),
            Some("https://example.test/v1/chat/completions"),
        ),
    )
    .unwrap();

    assert_eq!(anthropic.url, ANTHROPIC_MODELS_URL);
    assert_eq!(openai.url, "https://example.test/v1/models");
    assert!(openai
        .headers
        .contains(&("authorization".to_string(), "Bearer sk-openai".to_string())));
}

#[test]
fn authentication_status_distinguishes_protected_and_public_model_lists() {
    assert_eq!(
        classify_unauthenticated_response(reqwest::StatusCode::UNAUTHORIZED, ""),
        CloudLlmAuthenticationStatus::Verified
    );
    assert_eq!(
        classify_unauthenticated_response(
            reqwest::StatusCode::OK,
            r#"{"data":[{"id":"model-a"}]}"#
        ),
        CloudLlmAuthenticationStatus::NotRequired
    );
    assert_eq!(
        classify_unauthenticated_response(reqwest::StatusCode::OK, "<html>sign in</html>"),
        CloudLlmAuthenticationStatus::Inconclusive
    );
}

#[test]
fn provider_responses_parse_completion_text_as_complete() {
    let anthropic = json!({
        "content": [ { "type": "text", "text": "  Anthropic answer.  " } ],
        "stop_reason": "end_turn"
    });
    let openai = json!({
        "choices": [
            { "message": { "content": "  OpenAI-compatible answer.  " }, "finish_reason": "stop" }
        ]
    });

    assert_eq!(
        parse_provider_response("anthropic", &anthropic).unwrap(),
        CloudLlmGeneration {
            content: "Anthropic answer.".to_string(),
            truncated: false
        }
    );
    assert_eq!(
        parse_provider_response("openai_compatible", &openai).unwrap(),
        CloudLlmGeneration {
            content: "OpenAI-compatible answer.".to_string(),
            truncated: false
        }
    );
}

#[test]
fn replies_cut_off_at_the_output_limit_are_flagged_truncated() {
    let anthropic = json!({
        "content": [ { "type": "text", "text": "Partial answ" } ],
        "stop_reason": "max_tokens"
    });
    let openai = json!({
        "choices": [ { "message": { "content": "Partial answ" }, "finish_reason": "length" } ]
    });

    assert!(
        parse_provider_response("anthropic", &anthropic)
            .unwrap()
            .truncated
    );
    assert!(
        parse_provider_response("openai_compatible", &openai)
            .unwrap()
            .truncated
    );
}

#[test]
fn truncate_for_error_cuts_multi_byte_text_on_a_character_boundary() {
    // Every character is 3 bytes, so a byte cut at the limit lands mid-character.
    let body = "日".repeat(ERROR_BODY_CHARACTER_LIMIT + 7);

    let shortened = truncate_for_error(&body);

    assert_eq!(
        shortened,
        format!("{}...", "日".repeat(ERROR_BODY_CHARACTER_LIMIT))
    );
    let mixed = format!("{}é tail", "a".repeat(ERROR_BODY_CHARACTER_LIMIT - 1));
    assert_eq!(
        truncate_for_error(&mixed),
        format!("{}é...", "a".repeat(ERROR_BODY_CHARACTER_LIMIT - 1))
    );
    assert_eq!(truncate_for_error("short é"), "short é");
}
