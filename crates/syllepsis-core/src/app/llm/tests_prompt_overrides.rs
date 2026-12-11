//! Per-book system-prompt overrides reach the model on both routes: the local service (stored
//! notes, import chunks, unify drafts all funnel through `generate_proposal_for_note_*`) and the
//! shell-owned cloud prompt (`prepare_cloud_prompt_for_note_*`).

use crate::app::llm::{
    generate_proposal_for_note_with_service_and_options, prepare_cloud_prompt_for_note_with_options,
};
use crate::config::{LlmRouting, ModelRef};
use crate::error::CoreResult;
use crate::llm::prompts::{default_system_prompt, LlmTaskOptions};
use crate::llm::{LlmProvider, LlmRequest, LlmResponse, LlmService, LlmTask};
use crate::model::{Note, ObjectType};
use crate::storage::Book;

const CUSTOM_IMPORT_SPLIT_PROMPT: &str = "Split into notes. Reply with a JSON array only.";

fn book_with_import_split_override(override_text: &str) -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let mut book = Book::create(dir.path(), "Test").unwrap();
    book.config
        .llm
        .prompt_overrides
        .insert(LlmTask::ImportSplit, override_text.to_string());
    (dir, book)
}

/// A transient note like the one wrapping an import chunk.
fn import_chunk_note() -> Note {
    let mut note = Note::new(ObjectType::Note, "Import chunk", "syllepsis_001");
    note.body = "First idea. Second idea.".into();
    note
}

/// Records the system prompt it was sent.
struct SystemPromptRecordingProvider {
    seen_system_prompt: std::sync::Arc<std::sync::Mutex<String>>,
}

impl LlmProvider for SystemPromptRecordingProvider {
    fn name(&self) -> &str {
        crate::llm::selection::LOCAL_PROVIDER
    }

    fn complete(&self, request: &LlmRequest) -> CoreResult<LlmResponse> {
        *self.seen_system_prompt.lock().unwrap() = request.system.clone();
        Ok(LlmResponse {
            text: "[]".to_string(),
            truncated: false,
        })
    }
}

fn local_system_prompt_sent(book: &Book) -> String {
    let seen_system_prompt = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let provider = SystemPromptRecordingProvider {
        seen_system_prompt: seen_system_prompt.clone(),
    };
    let service = LlmService::new(Box::new(provider), LlmRouting::default());
    generate_proposal_for_note_with_service_and_options(
        book,
        &service,
        &import_chunk_note(),
        LlmTask::ImportSplit,
        None,
        &LlmTaskOptions::default(),
    )
    .unwrap();
    let sent = seen_system_prompt.lock().unwrap().clone();
    sent
}

fn cloud_system_prompt_sent(book: &mut Book) -> String {
    book.config.llm.routing.import_split = ModelRef::new("anthropic", "split-model");
    prepare_cloud_prompt_for_note_with_options(
        book,
        &import_chunk_note(),
        LlmTask::ImportSplit,
        None,
        &LlmTaskOptions::default(),
    )
    .unwrap()
    .system
}

#[test]
fn the_book_override_is_the_system_prompt_on_the_local_route() {
    let (_dir, book) = book_with_import_split_override(CUSTOM_IMPORT_SPLIT_PROMPT);
    assert_eq!(local_system_prompt_sent(&book), CUSTOM_IMPORT_SPLIT_PROMPT);
}

#[test]
fn the_book_override_is_the_system_prompt_on_the_cloud_route() {
    let (_dir, mut book) = book_with_import_split_override(CUSTOM_IMPORT_SPLIT_PROMPT);
    assert_eq!(
        cloud_system_prompt_sent(&mut book),
        CUSTOM_IMPORT_SPLIT_PROMPT
    );
}

#[test]
fn a_blank_book_override_sends_the_default_on_both_routes() {
    let (_dir, mut book) = book_with_import_split_override("   ");
    let default_prompt = default_system_prompt(LlmTask::ImportSplit);
    assert_eq!(local_system_prompt_sent(&book), default_prompt);
    assert_eq!(cloud_system_prompt_sent(&mut book), default_prompt);
}
