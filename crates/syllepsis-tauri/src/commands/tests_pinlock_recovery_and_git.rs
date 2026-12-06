//! Read-path recovery notice (`present`) and the git exclusion refresh after a lock change.

use std::time::SystemTime;

use syllepsis_core::crdt::select_crdt_backend;
use syllepsis_core::model::ObjectType;
use syllepsis_core::storage::{layout, write_atomic, Book, NoteStore};

use super::{app, present, set_note_pin_locked_with_state};
use crate::book_lock::lock_book;
use crate::pin_session::PinSession;
use crate::state::AppState;

/// A locked note whose body ciphertext is corrupt while an older plaintext CRDT sidecar remains.
fn book_with_damaged_locked_note(dir: &std::path::Path) -> (Book, String) {
    let book = Book::create(dir, "Test").unwrap();
    let key = app::set_book_pin(&book, "1234", None).unwrap();
    let mut note = book.new_note(ObjectType::Note, "damaged").unwrap();
    note.body = "older plaintext".into();
    book.save_note(&note).unwrap();
    let actor = syllepsis_core::sync::actor_id_for(&book.root).unwrap();
    let backend = select_crdt_backend(&book.config.sync);
    write_atomic(
        &layout::crdt_sidecar_path(&book.root, &note.id),
        &backend
            .new_document(&actor, "older plaintext")
            .snapshot()
            .unwrap(),
    )
    .unwrap();
    syllepsis_core::pinlock::encrypt_note(&mut note, &key).unwrap();
    note.body.push('A');
    book.save_note(&note).unwrap();
    (book, note.id.as_str().to_string())
}

#[test]
fn present_flags_a_body_recovered_from_a_stale_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (book, note_id) = book_with_damaged_locked_note(dir.path());
    let key = app::unlock_book(&book, "1234").unwrap();
    let dto = syllepsis_core::app::commands::get_note(&book, &note_id).unwrap();
    let mut session = PinSession::new();
    session.unlock(key, book.metadata.book_id.clone(), SystemTime::now());

    let presented = present(&book, dto, &mut session);

    assert!(presented.unlocked);
    assert_eq!(presented.body, "older plaintext");
    assert!(presented.body_recovered_from_stale_copy);
}

#[test]
fn present_does_not_flag_a_note_that_decrypts_normally() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let key = app::set_book_pin(&book, "1234", None).unwrap();
    let mut note = book.new_note(ObjectType::Note, "fine").unwrap();
    note.body = "fine body".into();
    book.save_note(&note).unwrap();
    app::set_note_pin_locked(&book, note.id.as_str(), true, &key).unwrap();
    let dto = syllepsis_core::app::commands::get_note(&book, note.id.as_str()).unwrap();
    let mut session = PinSession::new();
    session.unlock(key, book.metadata.book_id.clone(), SystemTime::now());

    let presented = present(&book, dto, &mut session);
    assert_eq!(presented.body, "fine body");
    assert!(!presented.body_recovered_from_stale_copy);
}

fn git_init(root: &std::path::Path) -> bool {
    std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(root)
        .status()
        .is_ok_and(|status| status.success())
}

#[test]
fn locking_a_note_in_a_git_book_adds_it_to_the_managed_gitignore_block() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    if !git_init(&book.root) {
        return; // no git on this machine
    }
    let key = app::set_book_pin(&book, "1234", None).unwrap();
    let mut note = book.new_note(ObjectType::Note, "diary").unwrap();
    note.body = "secret".into();
    book.save_note(&note).unwrap();
    let note_file = layout::note_filename(&note.id);
    let gitignore_path = book.root.join(".gitignore");
    let root = book.root.clone();
    let state = AppState::new();
    state
        .pin_session
        .lock()
        .unwrap()
        .unlock(key, book.metadata.book_id.clone(), SystemTime::now());
    *lock_book(&state.book) = Some(book);

    set_note_pin_locked_with_state(&state, note.id.as_str(), true).unwrap();
    let after_lock = std::fs::read_to_string(&gitignore_path).unwrap_or_default();
    assert!(
        after_lock.contains(&note_file),
        "locked note missing from .gitignore: {after_lock}"
    );

    set_note_pin_locked_with_state(&state, note.id.as_str(), false).unwrap();
    let after_unlock = std::fs::read_to_string(root.join(".gitignore")).unwrap_or_default();
    assert!(
        !after_unlock.contains(&note_file),
        "unlocked note still withheld: {after_unlock}"
    );
    drop(state);
    let stored = Book::open(&root).unwrap();
    assert!(!stored.store.read_note(&note.id).unwrap().is_pin_locked());
}
