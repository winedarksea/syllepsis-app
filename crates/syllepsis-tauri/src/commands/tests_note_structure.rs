//! Split and extract commands report a failed git-exclusion refresh as a warning: both notes are
//! saved by then, so an error would hide the change and invite a retry.

use syllepsis_core::app::commands as app;
use syllepsis_core::id::NoteId;
use syllepsis_core::model::ObjectType;
use syllepsis_core::storage::{Book, NoteStore};

use super::{extract_note_range_with_state, split_note_with_state};
use crate::book_lock::lock_book;
use crate::state::AppState;

const BODY: &str = "Opening.\n\n## Trial 14\n\nAngle 30.";
const TAIL: &str = "## Trial 14\n\nAngle 30.";

/// A git book whose managed `.gitignore` block is unterminated, so every exclusion refresh fails,
/// holding one note with [`BODY`].
fn state_with_broken_git_exclusion() -> (tempfile::TempDir, AppState, String) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    crate::git_test_support::init_git_repository_or_fail(&book.root);
    std::fs::write(
        book.root.join(".gitignore"),
        format!(
            "{}\n/old.md\n",
            syllepsis_core::publish::GITIGNORE_BLOCK_START
        ),
    )
    .unwrap();
    let mut note = book.new_note(ObjectType::Note, "Journal").unwrap();
    note.body = BODY.into();
    book.save_note(&note).unwrap();
    let note_id = note.id.as_str().to_string();
    let state = AppState::new();
    *lock_book(&state.book) = Some(book);
    (dir, state, note_id)
}

fn stored_body(state: &AppState, note_id: &str) -> String {
    let guard = lock_book(&state.book);
    let book = guard.as_ref().unwrap();
    book.store
        .read_note(&NoteId::parse(note_id).unwrap())
        .unwrap()
        .body
}

fn assert_git_exclusion_warning(warnings: &[String]) {
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("updating the git exclusion failed")),
        "got: {warnings:?}"
    );
}

#[test]
fn split_whose_git_exclusion_refresh_fails_succeeds_with_a_warning() {
    let (_dir, state, note_id) = state_with_broken_git_exclusion();
    let split_at = BODY.find(TAIL).unwrap();
    let request = app::SplitNoteRequest {
        note_id: note_id.clone(),
        split_at,
        expected_text_before_split: BODY[..split_at].to_string(),
        expected_text_after_split: TAIL.to_string(),
        second_title: None,
    };

    let (result, updated_note_ids) = split_note_with_state(&state, request).unwrap();

    assert_git_exclusion_warning(&result.placement_warnings);
    assert_eq!(stored_body(&state, &note_id), "Opening.");
    assert_eq!(stored_body(&state, &result.second.id), TAIL);
    assert!(updated_note_ids.contains(&result.second.id));
}

#[test]
fn extract_whose_git_exclusion_refresh_fails_succeeds_with_a_warning() {
    let (_dir, state, note_id) = state_with_broken_git_exclusion();
    let range_start = BODY.find(TAIL).unwrap();
    let request = app::ExtractNoteRangeRequest {
        note_id: note_id.clone(),
        range_start,
        range_end: BODY.len(),
        expected_text: TAIL.to_string(),
        new_title: Some("Trial 14".into()),
    };

    let (result, _) = extract_note_range_with_state(&state, request).unwrap();

    assert_git_exclusion_warning(&result.placement_warnings);
    assert_eq!(stored_body(&state, &result.extracted.id), TAIL);
    assert!(!stored_body(&state, &note_id).contains("Angle 30."));
}
