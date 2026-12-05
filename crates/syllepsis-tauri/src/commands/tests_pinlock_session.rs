//! The PIN session is bound to the book it was unlocked for: switching the open book (any path,
//! including ones that never call `PinSession::lock`, like opening a downloaded cloud notebook or
//! deleting the current book) must never let the old key lock or read notes in the new book.

use std::time::SystemTime;

use syllepsis_core::app::commands::{create_note, update_note};
use syllepsis_core::model::ObjectType;
use syllepsis_core::storage::{Book, NoteStore};

use super::{app, present, set_note_pin_locked_with_state};
use crate::book_lock::lock_book;
use crate::state::AppState;

fn book_with_pin_and_note(dir: &std::path::Path, pin: &str) -> (Book, String) {
    let book = Book::create(dir, "Test").unwrap();
    app::set_book_pin(&book, pin, None).unwrap();
    let mut dto = create_note(&book, ObjectType::Note, "Diary", None).unwrap();
    dto.body = "secret content".to_string();
    let saved = update_note(&book, dto).unwrap();
    (book, saved.id)
}

#[test]
fn a_session_from_the_previous_book_cannot_lock_a_note_in_the_newly_opened_book() {
    let state = AppState::new();
    let first_dir = tempfile::tempdir().unwrap();
    let (first_book, _) = book_with_pin_and_note(first_dir.path(), "1234");
    let first_key = app::unlock_book(&first_book, "1234").unwrap();
    state.pin_session.lock().unwrap().unlock(
        first_key,
        first_book.metadata.book_id.clone(),
        SystemTime::now(),
    );

    // Swap the open book without touching the session, as `open_downloaded_cloud_book` does.
    let second_dir = tempfile::tempdir().unwrap();
    let (second_book, second_note_id) = book_with_pin_and_note(second_dir.path(), "5678");
    *lock_book(&state.book) = Some(second_book);

    let error = set_note_pin_locked_with_state(&state, &second_note_id, true)
        .expect_err("the old book's key must not be used in the new book");
    assert_eq!(error, "book is locked");
    assert!(
        !state.pin_session.lock().unwrap().is_unlocked(),
        "the stale session must be cleared, not just ignored"
    );
    let guard = lock_book(&state.book);
    let book = guard.as_ref().unwrap();
    let stored = book
        .store
        .read_note(&syllepsis_core::id::NoteId::parse(&second_note_id).unwrap())
        .unwrap();
    assert!(!stored.is_pin_locked());
}

#[test]
fn a_session_for_the_open_book_locks_and_presents_the_note() {
    let state = AppState::new();
    let dir = tempfile::tempdir().unwrap();
    let (book, note_id) = book_with_pin_and_note(dir.path(), "1234");
    let key = app::unlock_book(&book, "1234").unwrap();
    state
        .pin_session
        .lock()
        .unwrap()
        .unlock(key, book.metadata.book_id.clone(), SystemTime::now());
    *lock_book(&state.book) = Some(book);

    let result = set_note_pin_locked_with_state(&state, &note_id, true).unwrap();
    assert!(result.note.pin_locked);
    assert!(
        result.note.unlocked,
        "the holding session still sees the note"
    );
    assert_eq!(result.note.body, "secret content");
    assert!(!result.recovered_from_stale_base);
}

#[test]
fn present_clears_a_session_bound_to_another_book() {
    let dir = tempfile::tempdir().unwrap();
    let (book, note_id) = book_with_pin_and_note(dir.path(), "1234");
    let key = app::unlock_book(&book, "1234").unwrap();
    app::set_note_pin_locked(&book, &note_id, true, &key).unwrap();
    let dto = syllepsis_core::app::commands::get_note(&book, &note_id).unwrap();

    let mut session = crate::pin_session::PinSession::new();
    session.unlock(key, "some-other-book-id", SystemTime::now());
    let presented = present(&book, dto, &mut session);
    assert!(!presented.unlocked);
    assert!(presented.body.is_empty());
    assert!(!session.is_unlocked());
}
