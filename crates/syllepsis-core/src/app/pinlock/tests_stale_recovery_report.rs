//! A locked note whose body ciphertext is damaged is restored from an older plaintext copy; every
//! path that persists that copy must report it, so the user can check the note.

use super::*;
use crate::model::{Note, ObjectType};
use crate::storage::atomic::write_atomic;
use crate::storage::layout;

/// A PIN book with one locked note whose body ciphertext is corrupt, while an older plaintext
/// CRDT sidecar still holds `stale_body` (the state an old, broken lock transition left).
fn book_with_damaged_locked_note(stale_body: &str) -> (tempfile::TempDir, Book, BookKey, Note) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut note = book.new_note(ObjectType::Note, "damaged").unwrap();
    note.summary = "summary".into();
    note.body = stale_body.into();
    book.save_note(&note).unwrap();
    let actor = crate::sync::actor_id_for(&book.root).unwrap();
    let backend = select_crdt_backend(&book.config.sync);
    write_atomic(
        &layout::crdt_sidecar_path(&book.root, &note.id),
        &backend.new_document(&actor, stale_body).snapshot().unwrap(),
    )
    .unwrap();
    pinlock::encrypt_note(&mut note, &key).unwrap();
    note.body.push('A');
    book.save_note(&note).unwrap();
    assert!(pinlock::decrypt_note(&note, &key).is_err());
    (dir, book, key, note)
}

#[test]
fn change_book_pin_reports_notes_reencrypted_from_a_stale_copy() {
    let (_dir, book, _key, damaged) = book_with_damaged_locked_note("older plaintext");
    let mut healthy = book.new_note(ObjectType::Note, "healthy").unwrap();
    healthy.body = "fine".into();
    book.save_note(&healthy).unwrap();
    let old_key = unlock_book(&book, "1234").unwrap();
    set_note_pin_locked(&book, healthy.id.as_str(), true, &old_key).unwrap();

    let outcome = change_book_pin(&book, "1234", "5678", None).unwrap();

    assert_eq!(
        outcome.notes_recovered_from_stale_base,
        vec![damaged.id.as_str().to_string()]
    );
    let stored = book.store.read_note(&damaged.id).unwrap();
    let plain = pinlock::decrypt_note(&stored, &outcome.new_key).unwrap();
    assert_eq!(plain.body, "older plaintext");
}

#[test]
fn change_book_pin_reports_nothing_when_every_note_decrypts() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut note = book.new_note(ObjectType::Note, "fine").unwrap();
    note.body = "fine".into();
    book.save_note(&note).unwrap();
    set_note_pin_locked(&book, note.id.as_str(), true, &key).unwrap();

    let outcome = change_book_pin(&book, "1234", "5678", None).unwrap();
    assert!(outcome.notes_recovered_from_stale_base.is_empty());
}

/// Starts a 1234 -> 5678 rotation that "crashes" before re-encrypting anything; the new keycheck
/// is already on disk, so the next PIN entry finishes the rotation.
fn interrupt_rotation_before_first_reencrypt(book: &Book) {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pinlock::rotation::rotate_book_pin_observing_each_reencrypt(
            book,
            "1234",
            "5678",
            None,
            &decrypt_note_with_recovery,
            &|_note| panic!("simulated crash mid-rotation"),
        )
    }));
    assert!(
        outcome.is_err(),
        "the simulated crash must interrupt the rotation"
    );
    assert!(pinlock::has_interrupted_rotation(book));
}

#[test]
fn unlock_reports_notes_a_resumed_rotation_restored_from_a_stale_copy() {
    let (_dir, book, _key, damaged) = book_with_damaged_locked_note("older plaintext");
    interrupt_rotation_before_first_reencrypt(&book);

    let outcome = unlock_book_reporting_recovery(&book, "1234").unwrap();

    assert_eq!(
        outcome.notes_recovered_from_stale_base,
        vec![damaged.id.as_str().to_string()]
    );
    let stored = book.store.read_note(&damaged.id).unwrap();
    let plain = pinlock::decrypt_note(&stored, &outcome.key).unwrap();
    assert_eq!(plain.body, "older plaintext");
}

#[test]
fn unlock_without_an_interrupted_rotation_reports_nothing() {
    let (_dir, book, _key, _damaged) = book_with_damaged_locked_note("older plaintext");
    let outcome = unlock_book_reporting_recovery(&book, "1234").unwrap();
    assert!(outcome.notes_recovered_from_stale_base.is_empty());
}
