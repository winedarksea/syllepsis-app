//! Cross-book search applies the in-book corpus rule: no locked, excluded, or commentary notes.

use super::*;
use syllepsis_core::app::lifecycle::set_category_private;
use syllepsis_core::app::pinlock::{set_book_pin, set_note_pin_locked};
use syllepsis_core::model::ObjectType;

fn no_category_flags() -> CategoryPrivacyFlags {
    CategoryPrivacyFlags::default()
}

fn book_with_note(body: &str) -> (tempfile::TempDir, Book, Note) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Other").unwrap();
    let mut note = book.new_note(ObjectType::Note, "Diary").unwrap();
    note.body = body.to_string();
    book.save_note(&note).unwrap();
    (dir, book, note)
}

#[test]
fn plain_note_matches_on_body() {
    let (_d, _book, note) = book_with_note("Breaker panel notes");
    assert!(cross_book_note_matches(
        &note,
        &no_category_flags(),
        "breaker"
    ));
    assert!(!cross_book_note_matches(
        &note,
        &no_category_flags(),
        "compost"
    ));
}

#[test]
fn search_excluded_note_is_not_a_cross_book_hit() {
    let (_d, _book, mut note) = book_with_note("breaker panel");
    note.metadata.lifecycle.exclude_from_search = true;
    assert!(!cross_book_note_matches(
        &note,
        &no_category_flags(),
        "breaker"
    ));
}

#[test]
fn pin_locked_note_is_not_a_cross_book_hit_even_on_its_ciphertext() {
    let (_d, book, note) = book_with_note("breaker panel");
    let key = set_book_pin(&book, "1234", None).unwrap();
    set_note_pin_locked(&book, note.id.as_str(), true, &key).unwrap();
    let locked = book.store.read_note(&note.id).unwrap();
    assert!(locked.is_pin_locked());

    // The title stays plaintext and the body is ciphertext: neither may produce a hit.
    assert!(!cross_book_note_matches(
        &locked,
        &no_category_flags(),
        "diary"
    ));
    let ciphertext_fragment: String = locked
        .body
        .chars()
        .take(8)
        .collect::<String>()
        .to_lowercase();
    assert!(!cross_book_note_matches(
        &locked,
        &no_category_flags(),
        &ciphertext_fragment
    ));
}

#[test]
fn note_in_a_private_category_is_not_a_cross_book_hit() {
    let (_d, book, mut note) = book_with_note("breaker panel");
    note.categories = vec!["diary".to_string()];
    book.save_note(&note).unwrap();
    set_category_private(&book, "diary", true).unwrap();
    let category_privacy = app::category_privacy_flags(&book).unwrap();
    assert!(!cross_book_note_matches(
        &note,
        &category_privacy,
        "breaker"
    ));
}
