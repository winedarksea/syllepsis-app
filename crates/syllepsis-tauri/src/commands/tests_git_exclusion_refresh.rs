//! The git exclusion follows privacy changes saved through the ordinary editor save path.

use syllepsis_core::app::dto::NoteDto;
use syllepsis_core::model::ObjectType;
use syllepsis_core::storage::{layout, Book};

use super::NoteGitWithholdingInputs;
use crate::book_lock::lock_book;
use crate::commands::notes::update_note_with_state;
use crate::state::AppState;

fn git_init(root: &std::path::Path) -> bool {
    std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(root)
        .status()
        .is_ok_and(|status| status.success())
}

#[test]
fn marking_a_note_private_via_update_note_in_a_git_book_adds_it_to_the_gitignore_block() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    if !git_init(&book.root) {
        return; // no git on this machine
    }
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
    let saved = update_note_with_state(&state, dto).unwrap();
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
