//! Lock-transition ordering (a failed lock must stay retryable) and the key/book binding check.

use super::*;
use crate::crdt::{CrdtBackend, LwwBackend};
use crate::model::ObjectType;
use crate::storage::layout;

fn book_with_pin_and_plain_note(body: &str) -> (tempfile::TempDir, Book, BookKey, NoteId) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut note = book.new_note(ObjectType::Note, "diary").unwrap();
    note.body = body.into();
    book.save_note(&note).unwrap();
    (dir, book, key, note.id)
}

/// Replace `path` with a non-empty directory so any atomic write or remove of it fails.
fn block_path_with_directory(path: &std::path::Path) {
    let _ = std::fs::remove_file(path);
    std::fs::create_dir_all(path.join("blocker")).unwrap();
}

#[test]
fn a_lock_that_fails_while_reseeding_the_crdt_sidecar_can_be_retried() {
    let (_dir, book, key, note_id) = book_with_pin_and_plain_note("secret body");
    let sidecar_path = layout::crdt_sidecar_path(&book.root, &note_id);
    block_path_with_directory(&sidecar_path);

    assert!(set_note_pin_locked(&book, note_id.as_str(), true, &key).is_err());
    // The note itself must not have been committed as locked, or a retry hits "already locked"
    // while the plaintext CRDT history it was meant to destroy is still on disk.
    let stored = book.store.read_note(&note_id).unwrap();
    assert!(!stored.is_pin_locked());
    assert_eq!(stored.body, "secret body");

    std::fs::remove_dir_all(&sidecar_path).unwrap();
    let retried = set_note_pin_locked(&book, note_id.as_str(), true, &key)
        .expect("the retry must complete the lock");
    assert!(retried.note.pin_locked);
    let actor = crate::sync::actor_id_for(&book.root).unwrap();
    let sidecar = LwwBackend
        .load_document(&actor, &std::fs::read(&sidecar_path).unwrap())
        .unwrap();
    assert_eq!(sidecar.text(), book.store.read_note(&note_id).unwrap().body);
}

#[test]
fn a_lock_that_fails_while_purging_the_embedding_sidecar_can_be_retried() {
    let (_dir, book, key, note_id) = book_with_pin_and_plain_note("secret body");
    let embedding_path = layout::embedding_sidecar_path(&book.root, &note_id);
    block_path_with_directory(&embedding_path);

    assert!(set_note_pin_locked(&book, note_id.as_str(), true, &key).is_err());
    assert!(!book.store.read_note(&note_id).unwrap().is_pin_locked());

    std::fs::remove_dir_all(&embedding_path).unwrap();
    set_note_pin_locked(&book, note_id.as_str(), true, &key).expect("retry must complete");
    assert!(book.store.read_note(&note_id).unwrap().is_pin_locked());
}

#[test]
fn locking_with_a_key_from_another_book_is_refused() {
    let (_dir, book, _key, note_id) = book_with_pin_and_plain_note("secret body");
    let other_dir = tempfile::tempdir().unwrap();
    let other_book = Book::create(other_dir.path(), "Other").unwrap();
    let foreign_key = set_book_pin(&other_book, "9876", None).unwrap();

    let error = set_note_pin_locked(&book, note_id.as_str(), true, &foreign_key)
        .expect_err("a key that does not match this book's keycheck must not stamp a note");
    assert!(error.to_string().contains("does not match"), "{error}");
    assert!(!book.store.read_note(&note_id).unwrap().is_pin_locked());
}

#[test]
fn set_and_change_pin_enforce_the_minimum_length() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let too_short = "1".repeat(crate::config::PrivacyConfig::MINIMUM_PIN_LENGTH_CHARACTERS - 1);
    assert!(set_book_pin(&book, &too_short, None).is_err());
    assert!(!is_pin_configured(&book));

    set_book_pin(&book, "1234", None).unwrap();
    assert!(change_book_pin(&book, "1234", &too_short, None).is_err());
    assert!(unlock_book(&book, "1234").is_ok());
}
