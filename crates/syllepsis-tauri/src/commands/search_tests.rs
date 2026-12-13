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
fn cross_book_hit_carries_an_excerpt_around_the_match() {
    let filler = "Unrelated opening words about the garden shed. ".repeat(8);
    let (_d, _book, note) = book_with_note(&format!("{filler}The Breaker panel sits by the door."));
    let hits = cross_book_hits(
        "Other",
        "/books/other",
        vec![note],
        &no_category_flags(),
        "breaker",
    );
    assert_eq!(hits.len(), 1);
    let excerpt = &hits[0].excerpt;
    // Windowed on the match (the long opening is cut), not the body's first 200 characters.
    assert!(excerpt.contains("Breaker panel"), "{excerpt}");
    assert!(excerpt.starts_with('…'), "{excerpt}");
    assert_eq!(hits[0].book_path, "/books/other");
}

#[test]
fn cross_book_excerpt_never_reveals_a_cloze_answer() {
    let (_d, _book, note) = book_with_note("Capital of France ||Paris|| for the quiz.");
    let hits = cross_book_hits(
        "Other",
        "/books/other",
        vec![note],
        &no_category_flags(),
        "capital",
    );
    assert_eq!(hits.len(), 1);
    let excerpt = &hits[0].excerpt;
    assert!(!excerpt.contains("Paris"), "{excerpt}");
    assert!(excerpt.contains("Capital of France"), "{excerpt}");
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

fn repeated_paragraphs(seed: usize, count: usize) -> String {
    (0..count)
        .map(|paragraph| {
            (0..40)
                .map(|word| format!("w{seed}x{paragraph}y{word}"))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[test]
fn overlap_and_diagnostics_commands_run_off_lock_and_drop_notes_hidden_meanwhile() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Overlap").unwrap();
    let mut long = book.new_note(ObjectType::Note, "Long").unwrap();
    long.body = repeated_paragraphs(1, 8);
    book.save_note(&long).unwrap();
    let mut copy = book.new_note(ObjectType::Note, "Copy").unwrap();
    // Unembedded notes: the copy is found through lexical containment alone.
    copy.body = long
        .body
        .split("\n\n")
        .take(3)
        .collect::<Vec<_>>()
        .join("\n\n");
    book.save_note(&copy).unwrap();
    let state = AppState::new();
    assert_eq!(
        overlap_candidates_off_lock(&state, copy.id.as_str()).unwrap_err(),
        "no book is open"
    );
    *lock_book(&state.book) = Some(book);

    let candidates = overlap_candidates_off_lock(&state, copy.id.as_str()).unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].note_id, long.id.to_string());
    let diagnostics = embedding_diagnostics_off_lock(&state).unwrap();
    assert_eq!(diagnostics.duplicates.len(), 1);

    copy.metadata.lifecycle.exclude_from_search = true;
    with_book!(state, book, {
        book.save_note(&copy).map_err(|e| e.to_string())
    })
    .unwrap();
    assert!(overlap_candidates_off_lock(&state, copy.id.as_str())
        .unwrap()
        .is_empty());
    assert!(overlap_candidates_off_lock(&state, long.id.as_str())
        .unwrap()
        .is_empty());
    assert!(embedding_diagnostics_off_lock(&state)
        .unwrap()
        .duplicates
        .is_empty());
}
