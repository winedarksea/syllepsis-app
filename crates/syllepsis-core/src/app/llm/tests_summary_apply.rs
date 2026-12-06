//! Summary results: a summary edited while the model ran is never overwritten without review, and
//! a replaced summary is kept as a previous-version footnote.

use super::*;
use crate::app::commands::{create_note, get_note, update_note};
use crate::app::commentary::{apply_commentary, list_commentary, ApplyCommentaryOptions};
use crate::app::dto::NoteDto;
use crate::config::ModelRef;
use crate::model::{CommentaryKind, CommentaryReviewWarning, CommentaryTargetField, ObjectType};
use crate::storage::Book;

fn book_with_auto_accept(auto_accept: bool) -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let mut book = Book::create(dir.path(), "Test").unwrap();
    book.config.llm.auto_accept = auto_accept;
    (dir, book)
}

fn seed_with_summary(book: &Book, summary: &str) -> NoteDto {
    let mut note = create_note(book, ObjectType::Note, "Breaker safety", None).unwrap();
    note.body = "Turn the breaker off before opening the panel.".into();
    note.summary = summary.into();
    update_note(book, note).unwrap()
}

fn set_summary(book: &Book, note_id: &str, summary: &str) {
    let mut note = get_note(book, note_id).unwrap();
    note.summary = summary.into();
    update_note(book, note).unwrap();
}

fn stored_summary(book: &Book, note_id: &str) -> String {
    get_note(book, note_id).unwrap().summary
}

/// A summarize result generated from the note as it is stored now.
fn summarize_result(book: &Book, note_id: &str, content: &str) -> Proposal {
    let note = get_note(book, note_id).unwrap();
    let mut proposal = Proposal::new(
        NoteId::parse(note_id).unwrap(),
        LlmTask::Summarize,
        ModelRef::new("local", "test"),
        content,
        true,
    );
    proposal.base_body_sha256 = Some(note_body_sha256_hex(&note.body));
    proposal.base_summary_sha256 = Some(note_body_sha256_hex(&note.summary));
    proposal
}

fn previous_summary_footnotes(book: &Book, note_id: &str) -> Vec<String> {
    list_commentary(book, note_id, true)
        .unwrap()
        .into_iter()
        .filter(|item| {
            item.metadata.kind == CommentaryKind::Footnote
                && item.metadata.target_field == Some(CommentaryTargetField::Summary)
        })
        .map(|item| item.body)
        .collect()
}

#[test]
fn a_summary_typed_during_generation_stays_a_proposal_under_auto_accept() {
    let (_dir, book) = book_with_auto_accept(true);
    let note = seed_with_summary(&book, "S0");
    let result = summarize_result(&book, &note.id, "Generated summary.");
    set_summary(&book, &note.id, "S1 typed while the model ran");

    let stored = store_llm_result_as_commentary(&book, &result, None, None).unwrap();

    assert!(stored.auto_applied_note.is_none());
    let warnings = &stored
        .commentary
        .commentary
        .as_ref()
        .unwrap()
        .review_warnings;
    assert!(warnings.contains(&CommentaryReviewWarning::StaleBase));
    assert_eq!(
        stored_summary(&book, &note.id),
        "S1 typed while the model ran"
    );
}

#[test]
fn manual_apply_of_a_stale_summary_refuses_unless_replacing_and_keeps_the_old_summary() {
    let (_dir, book) = book_with_auto_accept(false);
    let note = seed_with_summary(&book, "S0");
    let result = summarize_result(&book, &note.id, "Generated summary.");
    let stored = store_llm_result_as_commentary(&book, &result, None, None).unwrap();
    set_summary(&book, &note.id, "S1 edited after generation");

    assert!(apply_commentary(
        &book,
        &stored.commentary.id,
        ApplyCommentaryOptions::default()
    )
    .is_err());
    assert_eq!(
        stored_summary(&book, &note.id),
        "S1 edited after generation"
    );

    apply_commentary(
        &book,
        &stored.commentary.id,
        ApplyCommentaryOptions {
            force_replace: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(stored_summary(&book, &note.id), "Generated summary.");
    assert_eq!(
        previous_summary_footnotes(&book, &note.id),
        vec!["S1 edited after generation".to_string()]
    );
}

#[test]
fn an_auto_accepted_summary_keeps_the_hand_written_one_as_a_previous_version() {
    let (_dir, book) = book_with_auto_accept(true);
    let note = seed_with_summary(&book, "Hand-written summary.");
    let result = summarize_result(&book, &note.id, "Generated summary.");

    let stored = store_llm_result_as_commentary(&book, &result, None, None).unwrap();

    assert!(stored.auto_applied_note.is_some());
    assert_eq!(stored_summary(&book, &note.id), "Generated summary.");
    assert_eq!(
        previous_summary_footnotes(&book, &note.id),
        vec!["Hand-written summary.".to_string()]
    );
}
