//! Body-replacing accepts keep the replaced body as exactly one "Previous version" footnote,
//! whether the user accepts by hand or `auto_accept` applies it, and a result built from the
//! summary is stale once the summary changes.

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

fn seed(book: &Book, body: &str, summary: &str) -> NoteDto {
    let mut note = create_note(book, ObjectType::Note, "Breaker safety", None).unwrap();
    note.body = body.into();
    note.summary = summary.into();
    update_note(book, note).unwrap()
}

/// A `task` result generated from the note exactly as it is stored now.
fn fresh_result(book: &Book, note_id: &str, task: LlmTask, content: &str) -> Proposal {
    let note = get_note(book, note_id).unwrap();
    let mut proposal = Proposal::new(
        NoteId::parse(note_id).unwrap(),
        task,
        ModelRef::new("local", "test"),
        content,
        true,
    );
    proposal.base_body_sha256 = Some(note_body_sha256_hex(&note.body));
    proposal.base_summary_sha256 = Some(note_body_sha256_hex(&note.summary));
    proposal
}

fn previous_body_footnotes(book: &Book, note_id: &str) -> Vec<String> {
    list_commentary(book, note_id, true)
        .unwrap()
        .into_iter()
        .filter(|item| {
            item.metadata.kind == CommentaryKind::Footnote
                && item.metadata.target_field == Some(CommentaryTargetField::Body)
        })
        .map(|item| item.body)
        .collect()
}

#[test]
fn manual_accept_of_a_rewrite_keeps_the_previous_body_as_a_footnote() {
    let (_dir, book) = book_with_auto_accept(false);
    let note = seed(&book, "Original draft.", "");
    let result = fresh_result(&book, &note.id, LlmTask::Rewrite, "Model rewrite.");
    let stored = store_llm_result_as_commentary(&book, &result, None, None).unwrap();
    assert!(previous_body_footnotes(&book, &note.id).is_empty());

    apply_commentary(
        &book,
        &stored.commentary.id,
        ApplyCommentaryOptions::default(),
    )
    .unwrap();

    assert_eq!(get_note(&book, &note.id).unwrap().body, "Model rewrite.");
    assert_eq!(
        previous_body_footnotes(&book, &note.id),
        vec!["Original draft.".to_string()]
    );
}

#[test]
fn auto_accept_of_a_rewrite_writes_the_previous_version_footnote_once() {
    let (_dir, book) = book_with_auto_accept(true);
    let note = seed(&book, "Original draft.", "");
    let result = fresh_result(&book, &note.id, LlmTask::Rewrite, "Model rewrite.");

    let stored = store_llm_result_as_commentary(&book, &result, None, None).unwrap();

    assert!(stored.auto_applied_note.is_some());
    assert_eq!(
        previous_body_footnotes(&book, &note.id),
        vec!["Original draft.".to_string()]
    );
}

#[test]
fn a_refused_apply_leaves_no_previous_version_footnote() {
    let (_dir, book) = book_with_auto_accept(false);
    let note = seed(&book, "Original draft.", "");
    let result = fresh_result(&book, &note.id, LlmTask::Rewrite, "Model rewrite.");
    // Edited while the model ran: the stored proposal is stale and apply refuses it.
    let mut edited = get_note(&book, &note.id).unwrap();
    edited.body = "Edited during generation.".into();
    update_note(&book, edited).unwrap();
    let stored = store_llm_result_as_commentary(&book, &result, None, None).unwrap();

    assert!(apply_commentary(
        &book,
        &stored.commentary.id,
        ApplyCommentaryOptions::default()
    )
    .is_err());

    assert_eq!(
        get_note(&book, &note.id).unwrap().body,
        "Edited during generation."
    );
    assert!(previous_body_footnotes(&book, &note.id).is_empty());
}

#[test]
fn generate_from_summary_is_stale_when_the_summary_changed_during_generation() {
    let (_dir, book) = book_with_auto_accept(true);
    let note = seed(&book, "Old body.", "S0");
    let result = fresh_result(
        &book,
        &note.id,
        LlmTask::GenerateFromSummary,
        "Body generated from S0.",
    );
    let mut edited = get_note(&book, &note.id).unwrap();
    edited.summary = "S1 typed while the model ran".into();
    update_note(&book, edited).unwrap();

    let stored = store_llm_result_as_commentary(&book, &result, None, None).unwrap();

    assert!(stored.auto_applied_note.is_none());
    let warnings = &stored
        .commentary
        .commentary
        .as_ref()
        .unwrap()
        .review_warnings;
    assert!(warnings.contains(&CommentaryReviewWarning::StaleBase));
    assert_eq!(get_note(&book, &note.id).unwrap().body, "Old body.");
}

#[test]
fn a_rewrite_is_not_stale_when_only_the_summary_changed() {
    let (_dir, book) = book_with_auto_accept(false);
    let note = seed(&book, "Old body.", "S0");
    let result = fresh_result(&book, &note.id, LlmTask::Rewrite, "Rewritten body.");
    let mut edited = get_note(&book, &note.id).unwrap();
    edited.summary = "S1".into();
    update_note(&book, edited).unwrap();

    let stored = store_llm_result_as_commentary(&book, &result, None, None).unwrap();

    assert!(stored
        .commentary
        .commentary
        .as_ref()
        .unwrap()
        .review_warnings
        .is_empty());
}
