//! A PIN-locked note cannot go through the CRDT merge (its stored body is ciphertext), so a stale
//! editor save is detected against the decrypted stored body and refused instead of silently
//! overwriting a newer save.

use super::save_path::{
    editor_save_of_locked_note, pin_locked_note_with_body, stored_plaintext_body,
};
use super::*;
use crate::pinlock::BookKey;

fn stored_note(book: &Book, id: &str) -> Note {
    book.store.read_note(&NoteId::parse(id).unwrap()).unwrap()
}

/// What the tauri boundary does for an unlocked PIN-locked note: check staleness, then save.
fn editor_save(
    book: &Book,
    id: &str,
    new_body: &str,
    baseline: &str,
    key: &BookKey,
) -> CoreResult<NoteDto> {
    refuse_stale_pin_locked_editor_save(&stored_note(book, id), new_body, Some(baseline), key)?;
    update_note(
        book,
        editor_save_of_locked_note(book, id, new_body, baseline, key),
    )
}

#[test]
fn second_window_saving_from_the_same_baseline_is_refused_and_keeps_the_newer_body() {
    let (_dir, book) = book();
    let (id, key) = pin_locked_note_with_body(&book, "secret v1");
    editor_save(&book, &id, "secret v2", "secret v1", &key).unwrap();

    let refused = editor_save(&book, &id, "secret v1 plus typo", "secret v1", &key);

    assert!(
        matches!(refused, Err(CoreError::InvalidBook(_))),
        "{refused:?}"
    );
    assert_eq!(stored_plaintext_body(&book, &id, &key), "secret v2");
}

#[test]
fn stale_baseline_whose_text_already_matches_the_stored_body_is_allowed() {
    let (_dir, book) = book();
    let (id, key) = pin_locked_note_with_body(&book, "secret v1");
    editor_save(&book, &id, "secret v2", "secret v1", &key).unwrap();

    editor_save(&book, &id, "secret v2", "secret v1", &key).unwrap();

    assert_eq!(stored_plaintext_body(&book, &id, &key), "secret v2");
}

#[test]
fn consecutive_saves_that_advance_the_baseline_are_allowed() {
    let (_dir, book) = book();
    let (id, key) = pin_locked_note_with_body(&book, "secret v1");
    editor_save(&book, &id, "secret v2", "secret v1", &key).unwrap();
    editor_save(&book, &id, "secret v3", "secret v2", &key).unwrap();

    assert_eq!(stored_plaintext_body(&book, &id, &key), "secret v3");
    // No baseline (a caller that does not track one) is not checked.
    refuse_stale_pin_locked_editor_save(&stored_note(&book, &id), "other", None, &key).unwrap();
}
