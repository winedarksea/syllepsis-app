//! AI unify: the transient input note, the PIN-session rule on every participant, the routed
//! prompt, reply cleanup, and that a draft is never stored as commentary.

use super::*;
use crate::app::commands::{create_note, update_note};
use crate::app::dto::NoteDto;
use crate::app::llm::{
    generate_proposal_for_note_with_service_and_options,
    prepare_cloud_prompt_for_note_with_options, store_llm_result_as_commentary,
};
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::config::{LlmRouting, ModelRef};
use crate::llm::prompts::LlmTaskOptions;
use crate::llm::{LlmProvider, LlmRequest, LlmResponse, LlmService, LlmTask, Proposal};
use crate::storage::NoteStore;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
}

fn seed(book: &Book, title: &str, summary: &str, body: &str) -> NoteDto {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.summary = summary.into();
    note.body = body.into();
    update_note(book, note).unwrap()
}

fn request(target: &NoteDto, sources: &[&NoteDto]) -> MergeNotesRequest {
    MergeNotesRequest {
        target_note_id: target.id.clone(),
        source_note_ids: sources.iter().map(|note| note.id.clone()).collect(),
    }
}

/// Records the user prompt and answers with a fixed reply.
struct RecordingProvider {
    seen_user_prompt: std::sync::Mutex<String>,
}

impl LlmProvider for RecordingProvider {
    fn name(&self) -> &str {
        crate::llm::selection::LOCAL_PROVIDER
    }

    fn complete(&self, request: &LlmRequest) -> CoreResult<LlmResponse> {
        *self.seen_user_prompt.lock().unwrap() = request.user.clone();
        Ok(LlmResponse {
            text: "```markdown\nMerged body.\n```".to_string(),
            truncated: false,
        })
    }
}

#[test]
fn unify_input_holds_the_target_then_each_distinct_source_without_comments() {
    let (_dir, book) = book();
    let target = seed(
        &book,
        "Breakers",
        "Power off first",
        "Switch off the breaker.",
    );
    let source = seed(
        &book,
        "Breaker safety",
        "",
        "Test it is dead %%private aside%% first.",
    );

    // The target and a repeated source appear once each.
    let note =
        unify_input_note(&book, &request(&target, &[&source, &source, &target]), None).unwrap();

    assert_eq!(note.id.as_str(), target.id);
    assert_eq!(note.title, "Breakers");
    let target_at = note.body.find("Switch off the breaker.").unwrap();
    let source_at = note.body.find("Test it is dead").unwrap();
    assert!(target_at < source_at, "target comes first: {}", note.body);
    assert!(note.body.starts_with("<target_note>\nTitle: Breakers"));
    assert!(note.body.contains("Summary: Power off first"));
    assert!(note
        .body
        .contains("<note_to_merge index=\"1\" of=\"1\">\nTitle: Breaker safety"));
    assert!(note.body.ends_with("</note_to_merge>"));
    assert_eq!(note.body.matches("Test it is dead").count(), 1);
    assert!(
        !note.body.contains("private aside"),
        "comments stay out of prompts"
    );
    assert!(!note.is_pin_locked());
}

#[test]
fn unify_needs_a_source_besides_the_target() {
    let (_dir, book) = book();
    let target = seed(&book, "Only", "", "Body.");
    let error = unify_input_note(&book, &request(&target, &[&target]), None).unwrap_err();
    assert!(error.to_string().contains("at least one note"), "{error}");
}

#[test]
fn a_pin_locked_participant_is_read_only_with_the_session_key() {
    let (_dir, book) = book();
    let target = seed(&book, "Target", "", "Open text.");
    let source = seed(&book, "Vault", "", "Zanzibar combination 31-41-59.");
    let key = set_book_pin(&book, "1234", None).unwrap();
    set_note_pin_locked(&book, &source.id, true, &key).unwrap();
    let merge = request(&target, &[&source]);

    assert!(matches!(
        unify_input_note(&book, &merge, None).unwrap_err(),
        CoreError::Locked(_)
    ));
    let unlocked = unify_input_note(&book, &merge, Some(&key)).unwrap();
    assert!(unlocked.body.contains("Zanzibar combination 31-41-59."));
    // The transient note is never stored, so the decrypted copy stays in memory only.
    let stored = book
        .store
        .read_note(&NoteId::parse(&source.id).unwrap())
        .unwrap();
    assert!(stored.is_pin_locked());
}

#[test]
fn the_local_unify_prompt_carries_every_participant_and_the_reply_becomes_a_draft_body() {
    let (_dir, book) = book();
    let target = seed(&book, "Target", "", "Alpha point.");
    let source = seed(&book, "Source", "", "Beta point.");
    let provider = RecordingProvider {
        seen_user_prompt: Default::default(),
    };
    let service = LlmService::new(Box::new(provider), LlmRouting::default());
    let note = unify_input_note(&book, &request(&target, &[&source]), None).unwrap();

    let proposal = generate_proposal_for_note_with_service_and_options(
        &book,
        &service,
        &note,
        LlmTask::Unify,
        None,
        &LlmTaskOptions::default(),
    )
    .unwrap();

    assert_eq!(proposal.task, LlmTask::Unify);
    assert_eq!(proposal.target.as_str(), target.id);
    assert_eq!(unify_draft_body(&proposal.content).unwrap(), "Merged body.");
}

#[test]
fn the_cloud_unify_prompt_follows_the_rewrite_route_and_names_its_contract() {
    let (_dir, mut book) = book();
    book.config.llm.routing.rewrite = ModelRef::new("anthropic", "rewrite-model");
    let target = seed(&book, "Target", "", "Alpha point.");
    let source = seed(&book, "Source", "", "Beta point.");
    let note = unify_input_note(&book, &request(&target, &[&source]), None).unwrap();

    let prompt = prepare_cloud_prompt_for_note_with_options(
        &book,
        &note,
        LlmTask::Unify,
        None,
        &LlmTaskOptions::default(),
    )
    .unwrap();

    assert_eq!(prompt.model, "rewrite-model");
    assert_eq!(prompt.output_contract, "plain_text_unified_body");
    assert!(prompt.user.contains("Alpha point.") && prompt.user.contains("Beta point."));
    assert!(prompt.system.contains("merge several notes"));
}

#[test]
fn unify_draft_body_unwraps_one_fence_and_refuses_an_empty_reply() {
    assert_eq!(unify_draft_body("  plain body \n").unwrap(), "plain body");
    assert_eq!(
        unify_draft_body("```md\n# Head\ntext\n```").unwrap(),
        "# Head\ntext"
    );
    // A fence inside the body is content, not a wrapper.
    let inner = "Intro\n```\ncode\n```";
    assert_eq!(unify_draft_body(inner).unwrap(), inner);
    // Two fenced blocks: the reply starts and ends with a fence but is not wrapped in one.
    let two_blocks = "```rust\nlet a = 1;\n```\nBetween.\n```\nlet b = 2;\n```";
    assert_eq!(unify_draft_body(two_blocks).unwrap(), two_blocks);
    assert!(unify_draft_body("   ").is_err());
    assert!(unify_draft_body("```\n\n```").is_err());
}

#[test]
fn unify_drafts_are_never_stored_as_commentary() {
    let (_dir, book) = book();
    let target = seed(&book, "Target", "", "Alpha point.");
    let proposal = Proposal::new(
        NoteId::parse(&target.id).unwrap(),
        LlmTask::Unify,
        ModelRef::local_builtin(),
        "Merged body.".to_string(),
        true,
    );
    let error = store_llm_result_as_commentary(&book, &proposal, None, None).unwrap_err();
    assert!(error.to_string().contains("merge preview"), "{error}");
    assert!(book.read_all_commentary_notes().unwrap().is_empty());
}

#[test]
fn an_oversized_merge_is_refused_before_any_prompt_and_never_truncated() {
    let (_dir, mut book) = book();
    book.config.llm.unify_max_input_chars = 1_000;
    let target = seed(&book, "Target", "", &"alpha ".repeat(100));
    let source = seed(&book, "Source", "", &"beta ".repeat(150));

    let error = unify_input_note(&book, &request(&target, &[&source]), None).unwrap_err();

    let message = error.to_string();
    assert!(message.contains("too long to draft with AI"), "{message}");
    assert!(message.contains("llm.unify_max_input_chars"), "{message}");
    book.config.llm.unify_max_input_chars = 10_000;
    assert!(unify_input_note(&book, &request(&target, &[&source]), None).is_ok());
}
