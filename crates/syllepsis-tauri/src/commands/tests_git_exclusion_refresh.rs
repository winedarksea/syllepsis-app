//! The git exclusion follows privacy changes saved through the ordinary editor save path.

use syllepsis_core::app::dto::NoteDto;
use syllepsis_core::model::ObjectType;
use syllepsis_core::storage::{layout, Book};

use super::NoteGitWithholdingInputs;
use crate::book_lock::lock_book;
use crate::commands::notes::update_note_with_state;
use crate::state::AppState;

#[test]
fn marking_a_note_private_via_update_note_in_a_git_book_adds_it_to_the_gitignore_block() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    crate::git_test_support::init_git_repository_or_fail(&book.root);
    let mut note = book.new_note(ObjectType::Note, "diary").unwrap();
    note.body = "secret".into();
    book.save_note(&note).unwrap();
    let note_file = layout::note_filename(&note.id);
    let gitignore_path = book.root.join(".gitignore");
    let mut dto = NoteDto::from_note(&note);
    let state = AppState::new();
    *lock_book(&state.book) = Some(book);

    // The Private chip sets all three lifecycle flags and saves through `update_note`.
    dto.metadata.lifecycle.hidden = true;
    dto.metadata.lifecycle.exclude_from_search = true;
    dto.metadata.lifecycle.exclude_from_publish = true;
    let saved = update_note_with_state(&state, dto).unwrap().note;
    let after_private = std::fs::read_to_string(&gitignore_path).unwrap_or_default();
    assert!(
        after_private.contains(&note_file),
        "private note missing from .gitignore: {after_private}"
    );

    let mut dto = saved;
    dto.metadata.lifecycle.exclude_from_publish = false;
    update_note_with_state(&state, dto).unwrap();
    let after_public = std::fs::read_to_string(&gitignore_path).unwrap_or_default();
    assert!(
        !after_public.contains(&note_file),
        "public note still withheld: {after_public}"
    );
}

#[test]
fn withholding_inputs_ignore_plain_text_edits_but_see_new_image_references() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let mut note = book.new_note(ObjectType::Note, "draft").unwrap();
    note.body = "first words".into();
    let before = NoteGitWithholdingInputs::of(&note);

    note.body = "first words, and more".into();
    note.title = "renamed".into();
    assert_eq!(NoteGitWithholdingInputs::of(&note), before);

    note.body.push_str("\n\n![pic](assets/pic.png)");
    assert_ne!(NoteGitWithholdingInputs::of(&note), before);
}

#[test]
fn a_failed_refresh_after_committed_writes_is_a_message_naming_the_completed_change() {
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

    let message = super::refresh_git_exclusion_after_committed_writes(&book, "notes imported")
        .expect("an unterminated managed block fails the refresh");
    assert!(
        message.starts_with("notes imported, but updating the git exclusion failed"),
        "got: {message}"
    );
    let flag_error = super::refresh_git_exclusion_after_flag_change(&book).unwrap_err();
    assert!(
        flag_error.starts_with("setting saved, but"),
        "got: {flag_error}"
    );
}
