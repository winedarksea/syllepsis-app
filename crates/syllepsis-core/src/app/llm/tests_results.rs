//! Regression tests for storing LLM results as commentary, PIN-lock refusal, stale-base and
//! truncated/empty/hidden-comment review warnings, and `auto_accept`.

use super::*;
use crate::app::commands::{create_note, update_note};
use crate::app::commentary::{apply_commentary, ApplyCommentaryOptions};
use crate::app::dto::NoteDto;
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::config::{LlmRouting, ModelRef};
use crate::llm::{LlmProvider, LlmRequest, LlmResponse};
use crate::model::metadata::LockMode;
use crate::model::{CommentaryKind, CommentaryReviewWarning, CommentaryStatus, ObjectType};
use crate::storage::Book;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
}

fn seed(book: &Book, body: &str) -> NoteDto {
    let mut note = create_note(book, ObjectType::Note, "Breaker safety", None).unwrap();
    note.body = body.into();
    update_note(book, note).unwrap()
}

fn edit_body(book: &Book, note_id: &str, body: &str) {
    let mut note = crate::app::commands::get_note(book, note_id).unwrap();
    note.body = body.into();
    update_note(book, note).unwrap();
}

fn stored_body(book: &Book, note_id: &str) -> String {
    book.store
        .read_note(&NoteId::parse(note_id).unwrap())
        .unwrap()
        .body
}

/// A proposal generated from the note's current body (fresh base hash).
fn fresh_proposal(book: &Book, note: &NoteDto, task: LlmTask, content: &str) -> Proposal {
    let mut proposal = Proposal::new(
        NoteId::parse(&note.id).unwrap(),
        task,
        ModelRef::new(
            crate::llm::selection::LOCAL_PROVIDER,
            crate::onnx::manifest::BUNDLED_LLM_ID,
        ),
        content.to_string(),
        true,
    );
    proposal.base_body_sha256 = Some(note_body_sha256_hex(&stored_body(book, &note.id)));
    let stored_summary = crate::app::commands::get_note(book, &note.id)
        .unwrap()
        .summary;
    proposal.base_summary_sha256 = Some(note_body_sha256_hex(&stored_summary));
    proposal
}

/// Echoes a fixed reply, optionally flagged as cut off at the token limit.
struct FixedReplyProvider {
    reply: &'static str,
    truncated: bool,
}

impl LlmProvider for FixedReplyProvider {
    fn name(&self) -> &str {
        crate::llm::selection::LOCAL_PROVIDER
    }

    fn complete(&self, _request: &LlmRequest) -> CoreResult<LlmResponse> {
        Ok(LlmResponse {
            text: self.reply.to_string(),
            truncated: self.truncated,
        })
    }
}

fn fixed_service(reply: &'static str, truncated: bool) -> LlmService {
    LlmService::new(
        Box::new(FixedReplyProvider { reply, truncated }),
        LlmRouting::default(),
    )
}

fn warnings_of(result: &StoredLlmResult) -> Vec<CommentaryReviewWarning> {
    result
        .commentary
        .commentary
        .as_ref()
        .unwrap()
        .review_warnings
        .clone()
}

fn pin_lock(book: &Book, note_id: &str) {
    let key = set_book_pin(book, "1234", None).unwrap();
    set_note_pin_locked(book, note_id, true, &key).unwrap();
}

// ── Finding 1: PIN-locked notes ────────────────────────────────────────────────────────────

#[test]
fn prompt_preparation_refuses_a_pin_locked_note() {
    let (_d, mut book) = book();
    book.config.llm.routing.rewrite = ModelRef::new("anthropic", "claude-opus");
    let note = seed(&book, "private body");
    pin_lock(&book, &note.id);

    let cloud = prepare_cloud_prompt(&book, &note.id, LlmTask::Rewrite, None).unwrap_err();
    assert!(matches!(cloud, CoreError::Locked(_)), "{cloud}");

    let local = generate_proposal_with_service(
        &book,
        &fixed_service("rewritten", false),
        &note.id,
        LlmTask::Rewrite,
        None,
    )
    .unwrap_err();
    assert!(matches!(local, CoreError::Locked(_)), "{local}");
}

#[test]
fn a_result_for_a_note_pin_locked_during_generation_is_refused_and_not_stored() {
    let (_d, book) = book();
    let note = seed(&book, "private body");
    let proposal = fresh_proposal(&book, &note, LlmTask::Rewrite, "plaintext rewrite");
    pin_lock(&book, &note.id);
    let ciphertext_before = stored_body(&book, &note.id);

    let err = store_llm_result_as_commentary(&book, &proposal, Some("job-1"), None).unwrap_err();

    assert!(matches!(err, CoreError::Locked(_)), "{err}");
    assert!(book.read_all_commentary_notes().unwrap().is_empty());
    assert_eq!(stored_body(&book, &note.id), ciphertext_before);

    let cloud_err = proposal_from_cloud_completion(
        &book,
        CloudLlmCompletion {
            target_note_id: note.id.clone(),
            task: LlmTask::Rewrite,
            provider: "anthropic".into(),
            model: "claude-opus".into(),
            content: "plaintext rewrite".into(),
            truncated: false,
            base_body_sha256: proposal.base_body_sha256.clone(),
            base_summary_sha256: proposal.base_summary_sha256.clone(),
        },
        None,
    )
    .unwrap_err();
    assert!(matches!(cloud_err, CoreError::Locked(_)), "{cloud_err}");
}

// ── Finding 2: base-body hash ──────────────────────────────────────────────────────────────

#[test]
fn generation_records_the_body_hash_it_read() {
    let (_d, book) = book();
    let note = seed(&book, "Turn the breaker off first.");

    let proposal = generate_proposal_with_service(
        &book,
        &fixed_service("Switch the breaker off first.", false),
        &note.id,
        LlmTask::Grammar,
        None,
    )
    .unwrap();

    assert_eq!(
        proposal.base_body_sha256,
        Some(note_body_sha256_hex("Turn the breaker off first."))
    );
}

#[test]
fn a_rewrite_of_an_edited_note_stays_a_proposal_and_never_overwrites_the_edit() {
    let (_d, mut book) = book();
    book.config.llm.auto_accept = true;
    let note = seed(&book, "Original draft.");
    let proposal = fresh_proposal(&book, &note, LlmTask::Rewrite, "Model rewrite.");
    edit_body(
        &book,
        &note.id,
        "Original draft. Plus an edit typed during generation.",
    );

    let result = store_llm_result_as_commentary(&book, &proposal, Some("job-1"), None).unwrap();

    assert!(result.auto_applied_note.is_none());
    assert_eq!(
        warnings_of(&result),
        vec![CommentaryReviewWarning::StaleBase]
    );
    let err = apply_commentary(
        &book,
        &result.commentary.id,
        ApplyCommentaryOptions::default(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("stale"), "{err}");
    assert_eq!(
        stored_body(&book, &note.id),
        "Original draft. Plus an edit typed during generation."
    );
}

#[test]
fn a_proposal_with_an_unknown_base_is_treated_as_stale() {
    let (_d, book) = book();
    let note = seed(&book, "Original draft.");
    let mut proposal = fresh_proposal(&book, &note, LlmTask::Grammar, "Original draft!");
    proposal.base_body_sha256 = None;

    let result = store_llm_result_as_commentary(&book, &proposal, None, None).unwrap();

    assert_eq!(
        warnings_of(&result),
        vec![CommentaryReviewWarning::StaleBase]
    );
}

// ── Finding 3: truncated, empty, and hidden comments ───────────────────────────────────────

#[test]
fn a_local_reply_cut_off_at_the_token_limit_is_flagged_truncated() {
    let (_d, mut book) = book();
    book.config.llm.auto_accept = true;
    let note = seed(&book, "A long note about breakers.");
    let proposal = generate_proposal_with_service(
        &book,
        &fixed_service("A long note about", true),
        &note.id,
        LlmTask::Rewrite,
        None,
    )
    .unwrap();
    assert!(proposal.truncated);

    let result = store_llm_result_as_commentary(&book, &proposal, None, None).unwrap();

    assert_eq!(
        warnings_of(&result),
        vec![CommentaryReviewWarning::Truncated]
    );
    assert!(result.auto_applied_note.is_none());
    assert_eq!(stored_body(&book, &note.id), "A long note about breakers.");
}

#[test]
fn an_empty_reply_is_flagged_and_never_auto_applied() {
    let (_d, mut book) = book();
    book.config.llm.auto_accept = true;
    let note = seed(&book, "Keep this body.");
    let proposal = fresh_proposal(&book, &note, LlmTask::Grammar, "  \n");

    let result = store_llm_result_as_commentary(&book, &proposal, None, None).unwrap();

    assert_eq!(
        warnings_of(&result),
        vec![CommentaryReviewWarning::EmptyReply]
    );
    assert!(result.auto_applied_note.is_none());
    assert_eq!(stored_body(&book, &note.id), "Keep this body.");
}

#[test]
fn hidden_comments_dropped_by_a_rewrite_are_reattached_and_flagged() {
    let (_d, book) = book();
    let note = seed(
        &book,
        "Check the panel %%ask Sam about the 2019 fault%% first.",
    );
    let proposal = fresh_proposal(&book, &note, LlmTask::Rewrite, "Inspect the panel first.");

    let result = store_llm_result_as_commentary(&book, &proposal, None, None).unwrap();

    assert_eq!(
        warnings_of(&result),
        vec![CommentaryReviewWarning::HiddenCommentsReattached]
    );
    assert_eq!(
        result.commentary.body,
        "Inspect the panel first.\n\n%%ask Sam about the 2019 fault%%"
    );
    let applied = apply_commentary(
        &book,
        &result.commentary.id,
        ApplyCommentaryOptions::default(),
    )
    .unwrap();
    assert!(applied.body.contains("%%ask Sam about the 2019 fault%%"));
}

#[test]
fn a_body_reply_wrapped_in_a_fence_is_unwrapped_unless_the_note_is_itself_one_code_block() {
    let (_d, book) = book();
    let prose = seed(&book, "Check the panel first.");
    let wrapped = fresh_proposal(
        &book,
        &prose,
        LlmTask::Grammar,
        "```markdown\nCheck the panel first!\n```",
    );
    let result = store_llm_result_as_commentary(&book, &wrapped, None, None).unwrap();
    assert_eq!(result.commentary.body, "Check the panel first!");
    assert!(warnings_of(&result).is_empty());

    let code_note = seed(&book, "```sh\nls\n```");
    let code_reply = fresh_proposal(&book, &code_note, LlmTask::Rewrite, "```sh\nls\n```");
    let result = store_llm_result_as_commentary(&book, &code_reply, None, None).unwrap();
    assert_eq!(result.commentary.body, "```sh\nls\n```");
}

#[test]
fn a_rewrite_that_drops_a_cloze_is_flagged_and_never_auto_applied() {
    let (_d, mut book) = book();
    book.config.llm.auto_accept = true;
    let note = seed(&book, "The capital is ||c1::Paris|city||.");
    let proposal = fresh_proposal(&book, &note, LlmTask::Rewrite, "The capital is Paris.");

    let result = store_llm_result_as_commentary(&book, &proposal, None, None).unwrap();

    assert_eq!(
        warnings_of(&result),
        vec![CommentaryReviewWarning::ProtectedMarkupChanged]
    );
    assert!(result.auto_applied_note.is_none());
    assert_eq!(
        stored_body(&book, &note.id),
        "The capital is ||c1::Paris|city||."
    );
}

// ── auto_accept ────────────────────────────────────────────────────────────────────────────

#[test]
fn auto_accept_off_keeps_every_result_as_an_open_proposal() {
    let (_d, book) = book();
    assert!(!book.config.llm.auto_accept);
    let note = seed(&book, "Original draft.");
    let proposal = fresh_proposal(&book, &note, LlmTask::Rewrite, "Model rewrite.");

    let result = store_llm_result_as_commentary(&book, &proposal, Some("job-1"), None).unwrap();

    assert!(result.auto_applied_note.is_none());
    let meta = result.commentary.commentary.unwrap();
    assert_eq!(meta.status, CommentaryStatus::Open);
    assert_eq!(meta.job_id.as_deref(), Some("job-1"));
    assert_eq!(stored_body(&book, &note.id), "Original draft.");
}

#[test]
fn auto_accept_applies_a_clean_rewrite_and_keeps_the_previous_version() {
    let (_d, mut book) = book();
    book.config.llm.auto_accept = true;
    let note = seed(&book, "Original draft.");
    let proposal = fresh_proposal(&book, &note, LlmTask::Rewrite, "Model rewrite.");

    let result = store_llm_result_as_commentary(&book, &proposal, Some("job-1"), None).unwrap();

    let applied = result
        .auto_applied_note
        .expect("clean result is auto-applied");
    assert_eq!(applied.body, "Model rewrite.");
    assert!(applied.metadata.authorship.ai_generated);
    assert_eq!(stored_body(&book, &note.id), "Model rewrite.");
    let commentary = book.read_all_commentary_notes().unwrap();
    let merged = commentary
        .iter()
        .find(|c| c.id.to_string() == result.commentary.id)
        .unwrap();
    assert_eq!(
        merged.commentary.as_ref().unwrap().status,
        CommentaryStatus::Merged
    );
    assert!(
        commentary.iter().any(|c| {
            c.body == "Original draft."
                && c.commentary.as_ref().unwrap().kind == CommentaryKind::Footnote
        }),
        "the previous body is kept as a previous-version commentary"
    );
}

#[test]
fn auto_accept_applies_a_summary() {
    let (_d, mut book) = book();
    book.config.llm.auto_accept = true;
    let note = seed(&book, "Turn the breaker off first. Then test.");
    let proposal = fresh_proposal(&book, &note, LlmTask::Summarize, "Breaker off first.");

    let result = store_llm_result_as_commentary(&book, &proposal, None, None).unwrap();

    assert_eq!(
        result.auto_applied_note.unwrap().summary,
        "Breaker off first."
    );
}

#[test]
fn auto_accept_leaves_lifecycle_locked_notes_as_proposals() {
    for lock in [LockMode::UnlockDelay, LockMode::FactCheckGate] {
        let (_d, mut book) = book();
        book.config.llm.auto_accept = true;
        let note = seed(&book, "Carefully written.");
        crate::app::lifecycle::set_note_lock(&book, &note.id, lock).unwrap();
        let proposal = fresh_proposal(&book, &note, LlmTask::Rewrite, "Impulsive rewrite.");

        let result = store_llm_result_as_commentary(&book, &proposal, None, None).unwrap();

        assert!(result.auto_applied_note.is_none(), "{lock:?}");
        assert_eq!(stored_body(&book, &note.id), "Carefully written.");
        assert!(
            !book
                .read_all_commentary_notes()
                .unwrap()
                .iter()
                .any(|c| c.body == "Carefully written."),
            "{lock:?}: no previous version is written when nothing is applied"
        );
    }
}

#[test]
fn auto_accept_never_applies_fact_check_results() {
    let (_d, mut book) = book();
    book.config.llm.auto_accept = true;
    let note = seed(&book, "Solar pays back in two years guaranteed.");
    let proposal = fresh_proposal(
        &book,
        &note,
        LlmTask::FactCheck,
        "assessment: SOME_QUESTIONABLE_POINTS\nnotes: The guarantee needs support.",
    );

    let result = store_llm_result_as_commentary(&book, &proposal, None, None).unwrap();

    assert!(result.auto_applied_note.is_none());
    let meta = result.commentary.commentary.unwrap();
    assert_eq!(meta.kind, CommentaryKind::FactCheck);
    assert_eq!(meta.status, CommentaryStatus::Open);
}

#[test]
fn import_split_results_are_not_stored_as_commentary() {
    let (_d, book) = book();
    let note = seed(&book, "Chunk.");
    let proposal = fresh_proposal(&book, &note, LlmTask::ImportSplit, "[]");
    assert!(store_llm_result_as_commentary(&book, &proposal, None, None).is_err());
}
