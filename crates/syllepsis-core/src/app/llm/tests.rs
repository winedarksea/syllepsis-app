use super::*;
use crate::app::commands::{create_note, update_note};
use crate::app::dto::NoteDto;
use crate::config::ModelRef;
use crate::model::ObjectType;
use crate::storage::Book;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
}

fn seed(book: &Book, body: &str) -> NoteDto {
    let mut n = create_note(book, ObjectType::Note, "Breaker safety", None).unwrap();
    n.body = body.into();
    update_note(book, n).unwrap()
}

#[test]
fn status_reports_local_default_as_not_live_when_model_absent() {
    let (_d, book) = book();
    let status = llm_status(&book);
    assert_eq!(status.provider, crate::llm::selection::LOCAL_PROVIDER);
    assert!(!status.live);
    assert!(status.enabled);
}

#[test]
fn route_status_reports_unavailable_when_local_model_is_missing() {
    let (_d, book) = book();
    let routes = llm_route_statuses(&book);
    let summarize = routes
        .iter()
        .find(|route| route.task == LlmTask::Summarize)
        .unwrap();

    assert_eq!(summarize.provider, crate::llm::selection::LOCAL_PROVIDER);
    assert_eq!(summarize.execution_mode, LlmExecutionMode::Unavailable);
    assert!(!summarize.available);
}

#[test]
fn generate_proposal_errors_when_local_model_is_missing() {
    let (_d, book) = book();
    let note = seed(&book, "Turn the breaker off first.");

    let err = generate_proposal(&book, &note.id, LlmTask::Summarize).unwrap_err();

    assert!(err.to_string().contains("local LLM model"));
}

#[test]
fn route_status_reports_cloud_for_cloud_routed_task() {
    let (_d, mut book) = book();
    book.config.llm.routing.fact_check = ModelRef::new("anthropic", "claude-opus");

    let routes = llm_route_statuses(&book);
    let fact_check = routes
        .iter()
        .find(|route| route.task == LlmTask::FactCheck)
        .unwrap();

    assert_eq!(fact_check.provider, "anthropic");
    assert_eq!(fact_check.model, "claude-opus");
    assert_eq!(fact_check.execution_mode, LlmExecutionMode::Cloud);
    assert!(fact_check.available);
}

#[test]
fn route_status_reports_disabled_when_llm_is_disabled() {
    let (_d, mut book) = book();
    book.config.llm.enabled = false;

    let routes = llm_route_statuses(&book);

    assert!(routes
        .iter()
        .all(|route| route.execution_mode == LlmExecutionMode::Disabled));
    assert!(routes.iter().all(|route| !route.available));
}

#[test]
fn queued_job_request_serializes_task_options() {
    let request = QueuedLlmJobRequest {
        target_note_id: "note-1".into(),
        task: LlmTask::Rewrite,
        model_override: Some(ModelRef::new("local", "gemma")),
        style_card_id: Some("style-1".into()),
        style_overrides: Some("Use short paragraphs.".into()),
        summary_variant: crate::llm::prompts::SummaryVariant::Mnemonic,
        rewrite_mode: crate::llm::prompts::RewriteMode::Simplify,
        for_proposal_id: None,
    };

    let json = serde_json::to_value(&request).unwrap();

    assert_eq!(json["task"], "rewrite");
    assert_eq!(json["style_card_id"], "style-1");
    assert_eq!(json["summary_variant"], "mnemonic");
    assert_eq!(json["rewrite_mode"], "simplify");
}

#[test]
fn prepare_cloud_prompt_uses_routed_provider_model_and_note_text() {
    let (_d, mut book) = book();
    book.config.llm.routing.fact_check = ModelRef::new("anthropic", "claude-opus");
    let note = seed(&book, "Solar pays back in two years guaranteed.");

    let prompt = prepare_cloud_prompt(&book, &note.id, LlmTask::FactCheck, None).unwrap();

    assert_eq!(prompt.provider, "anthropic");
    assert_eq!(prompt.model, "claude-opus");
    assert_eq!(prompt.output_contract, "plain_text_fact_check");
    assert!(prompt.user.contains("Solar pays back"));
    assert!(prompt.system.contains("fact-checking"));
}

#[test]
fn prepare_cloud_prompt_rejects_local_route() {
    let (_d, book) = book();
    let note = seed(&book, "Use the local default.");
    let err = prepare_cloud_prompt(&book, &note.id, LlmTask::Summarize, None).unwrap_err();
    assert!(err.to_string().contains("not a cloud provider"));
}

#[test]
fn prepare_cloud_prompt_accepts_per_action_model_override() {
    let (_d, book) = book();
    let note = seed(&book, "Use a stronger cloud model for this one check.");

    let prompt = prepare_cloud_prompt(
        &book,
        &note.id,
        LlmTask::FactCheck,
        Some(ModelRef::new("anthropic", "claude-sonnet")),
    )
    .unwrap();

    assert_eq!(prompt.provider, "anthropic");
    assert_eq!(prompt.model, "claude-sonnet");
    assert_eq!(prompt.task, LlmTask::FactCheck);
}

#[test]
fn cloud_completion_wraps_as_live_provider_labeled_proposal() {
    let (_d, book) = book();
    let note = seed(&book, "Cloud provider returns this answer.");

    let proposal = proposal_from_cloud_completion(
        &book,
        CloudLlmCompletion {
            target_note_id: note.id.clone(),
            task: LlmTask::DevilsAdvocate,
            provider: "openai".into(),
            model: "gpt-4.1".into(),
            content: "A counterpoint.".into(),
            truncated: false,
            base_body_sha256: Some("abc123".into()),
            base_summary_sha256: Some("def456".into()),
        },
        None,
    )
    .unwrap();

    assert_eq!(proposal.target.to_string(), note.id);
    assert_eq!(proposal.provider, "openai");
    assert_eq!(proposal.model, "gpt-4.1");
    assert_eq!(proposal.content, "A counterpoint.");
    assert!(proposal.live);
    assert_eq!(proposal.base_body_sha256.as_deref(), Some("abc123"));
    assert_eq!(proposal.base_summary_sha256.as_deref(), Some("def456"));
}

#[test]
fn prepare_cloud_prompt_records_the_body_hash_it_was_built_from() {
    let (_d, mut book) = book();
    book.config.llm.routing.rewrite = ModelRef::new("anthropic", "claude-opus");
    let note = seed(&book, "Solar pays back in two years.");

    let prompt = prepare_cloud_prompt(&book, &note.id, LlmTask::Rewrite, None).unwrap();

    assert_eq!(
        prompt.base_body_sha256,
        Some(note_body_sha256_hex("Solar pays back in two years."))
    );
}

/// Fails the test if the model is ever asked for anything.
struct NeverCalledProvider;

impl crate::llm::LlmProvider for NeverCalledProvider {
    fn name(&self) -> &str {
        crate::llm::selection::LOCAL_PROVIDER
    }

    fn complete(&self, _request: &crate::llm::LlmRequest) -> CoreResult<crate::llm::LlmResponse> {
        panic!("empty input reached the model");
    }
}

#[test]
fn empty_input_is_refused_before_any_prompt_or_model_is_reached() {
    let (_d, mut book) = book();
    book.config.llm.routing.summarize = ModelRef::new("anthropic", "claude-haiku");
    let note = seed(&book, "  %%only a private aside%%  ");

    let cloud_error = prepare_cloud_prompt(&book, &note.id, LlmTask::Summarize, None).unwrap_err();
    assert!(cloud_error
        .to_string()
        .contains("nothing was sent to the model"));

    let service = LlmService::new(
        Box::new(NeverCalledProvider),
        crate::config::LlmRouting::default(),
    );
    let local_error =
        generate_proposal_with_service(&book, &service, &note.id, LlmTask::Grammar, None)
            .unwrap_err();
    assert!(local_error
        .to_string()
        .contains("nothing was sent to the model"));
}
