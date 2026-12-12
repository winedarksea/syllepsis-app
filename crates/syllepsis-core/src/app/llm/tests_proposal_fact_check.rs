//! The fact-check gate judges the proposed text and approves only that exact text.

use super::*;
use crate::app::commands::{create_note, update_note};
use crate::app::commentary::{
    apply_commentary, create_commentary, get_commentary, update_commentary, ApplyCommentaryOptions,
};
use crate::app::dto::NoteDto;
use crate::app::llm::{note_body_sha256_hex, store_llm_result_as_commentary};
use crate::config::ModelRef;
use crate::llm::prompts;
use crate::llm::{LlmTask, Proposal};
use crate::model::metadata::LockMode;
use crate::model::{CommentaryKind, ObjectType};
use crate::storage::NoteStore;

const SAVED_BODY: &str = "Solar panels pay back in about eight years.";
const PROPOSED_BODY: &str = "Solar panels pay back in two years, guaranteed.";

fn gated_book_with_proposal() -> (tempfile::TempDir, Book, NoteDto, NoteDto) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let mut note = create_note(&book, ObjectType::Note, "Solar", None).unwrap();
    note.body = SAVED_BODY.into();
    let note = update_note(&book, note).unwrap();
    let mut stored = book
        .store
        .read_note(&NoteId::parse(&note.id).unwrap())
        .unwrap();
    stored.metadata.lifecycle.lock = LockMode::FactCheckGate;
    book.save_note(&stored).unwrap();
    let proposal =
        create_commentary(&book, &note.id, CommentaryKind::Proposal, PROPOSED_BODY).unwrap();
    (dir, book, note, proposal)
}

fn ids(note: &NoteDto, proposal: &NoteDto) -> (NoteId, NoteId) {
    (
        NoteId::parse(&note.id).unwrap(),
        NoteId::parse(&proposal.id).unwrap(),
    )
}

/// A fact-check reply for `checked_note`, as the job path wraps it (base hash of its body).
fn fact_check_result(checked_note: &Note, reply: &str, truncated: bool) -> Proposal {
    let mut result = Proposal::new(
        checked_note.id.clone(),
        LlmTask::FactCheck,
        ModelRef::new("anthropic", "claude-haiku"),
        reply.to_string(),
        true,
    );
    result.truncated = truncated;
    result.base_body_sha256 = Some(note_body_sha256_hex(&checked_note.body));
    result
}

const PASSING_REPLY: &str = "assessment: STRONG_EVIDENCE\nnotes: |\n  Fine.";

#[test]
fn the_gate_check_prompt_carries_the_proposed_text_not_the_saved_note() {
    let (_dir, book, note, proposal) = gated_book_with_proposal();
    let (note_id, proposal_id) = ids(&note, &proposal);

    let input = fact_check_input_note_for_proposal(&book, &note_id, &proposal_id, None).unwrap();

    assert_eq!(input.id, note_id);
    assert_eq!(input.title, "Solar");
    let (_system, user) = prompts::build(LlmTask::FactCheck, &input, &[]);
    assert!(user.contains(PROPOSED_BODY));
    assert!(!user.contains(SAVED_BODY));
}

#[test]
fn only_an_open_body_proposal_of_the_target_can_be_checked() {
    let (_dir, book, note, _proposal) = gated_book_with_proposal();
    let note_id = NoteId::parse(&note.id).unwrap();
    let critique =
        create_commentary(&book, &note.id, CommentaryKind::Critique, "Too optimistic").unwrap();
    let critique_id = NoteId::parse(&critique.id).unwrap();
    assert!(fact_check_input_note_for_proposal(&book, &note_id, &critique_id, None).is_err());

    let mut other = create_note(&book, ObjectType::Note, "Other", None).unwrap();
    other.body = "Other text.".into();
    let other = update_note(&book, other).unwrap();
    let other_proposal =
        create_commentary(&book, &other.id, CommentaryKind::Proposal, "Other draft").unwrap();
    let other_proposal_id = NoteId::parse(&other_proposal.id).unwrap();
    assert!(fact_check_input_note_for_proposal(&book, &note_id, &other_proposal_id, None).is_err());
}

#[test]
fn a_blank_proposal_is_refused_before_any_check() {
    let (_dir, book, note, _proposal) = gated_book_with_proposal();
    let blank =
        create_commentary(&book, &note.id, CommentaryKind::Proposal, " %%aside%% ").unwrap();
    let (note_id, blank_id) = ids(&note, &blank);
    let error = fact_check_input_note_for_proposal(&book, &note_id, &blank_id, None).unwrap_err();
    assert!(
        error.to_string().contains("no text to fact-check"),
        "{error}"
    );
}

#[test]
fn a_passing_check_of_the_proposed_text_lets_it_apply() {
    let (_dir, book, note, proposal) = gated_book_with_proposal();
    let (note_id, proposal_id) = ids(&note, &proposal);
    let input = fact_check_input_note_for_proposal(&book, &note_id, &proposal_id, None).unwrap();

    store_llm_result_as_commentary(
        &book,
        &fact_check_result(&input, PASSING_REPLY, false),
        None,
        Some(&proposal_id),
    )
    .unwrap();

    let applied = apply_commentary(&book, &proposal.id, ApplyCommentaryOptions::default()).unwrap();
    assert_eq!(applied.body, PROPOSED_BODY);
}

#[test]
fn a_proposal_edited_while_it_was_being_checked_is_not_approved() {
    let (_dir, book, note, proposal) = gated_book_with_proposal();
    let (note_id, proposal_id) = ids(&note, &proposal);
    let input = fact_check_input_note_for_proposal(&book, &note_id, &proposal_id, None).unwrap();
    let mut edited = get_commentary(&book, &proposal.id).unwrap();
    edited.body = "Solar panels pay back in one year.".into();
    update_commentary(&book, edited).unwrap();

    // The check of the old text finishes after the edit and links to the proposal.
    store_llm_result_as_commentary(
        &book,
        &fact_check_result(&input, PASSING_REPLY, false),
        None,
        Some(&proposal_id),
    )
    .unwrap();

    let error = apply_commentary(&book, &proposal.id, ApplyCommentaryOptions::default())
        .expect_err("the verdict judged other text");
    assert!(
        error.to_string().contains("requires a passing fact-check"),
        "{error}"
    );
}

#[test]
fn a_truncated_reply_with_a_passing_label_never_passes() {
    let (_dir, book, note, proposal) = gated_book_with_proposal();
    let (note_id, proposal_id) = ids(&note, &proposal);
    let input = fact_check_input_note_for_proposal(&book, &note_id, &proposal_id, None).unwrap();

    let stored = store_llm_result_as_commentary(
        &book,
        &fact_check_result(&input, PASSING_REPLY, true),
        None,
        Some(&proposal_id),
    )
    .unwrap();

    let metadata = stored.commentary.commentary.unwrap();
    assert_eq!(metadata.fact_check_passed, Some(false));
    assert!(apply_commentary(&book, &proposal.id, ApplyCommentaryOptions::default()).is_err());
}
