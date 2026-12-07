//! The placement commands' shell side: the off-lock suggestions path and insert-after results.
//! Ranking itself is covered in core (`app/search_cache_placement_tests.rs`).

use super::*;
use crate::book_lock::lock_book;
use syllepsis_core::model::{ObjectType, PriorEdge, PriorRef};
use syllepsis_core::storage::Book;

#[test]
fn placement_suggestions_need_an_open_book_and_answer_every_requested_id_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Placement").unwrap();
    let mut first = book.new_note(ObjectType::Note, "First").unwrap();
    first.body = "kitchen sink faucet".into();
    book.save_note(&first).unwrap();
    let second = book.new_note(ObjectType::Note, "Second").unwrap();
    book.save_note(&second).unwrap();
    let ids = vec![second.id.to_string(), first.id.to_string()];

    let state = AppState::new();
    assert_eq!(
        placement_suggestions_off_lock(&state, &ids).unwrap_err(),
        "no book is open"
    );
    *lock_book(&state.book) = Some(book);

    // Not embedded yet: an entry per id, with nothing suggested.
    let suggestions = placement_suggestions_off_lock(&state, &ids).unwrap();
    let returned_ids: Vec<&str> = suggestions.iter().map(|s| s.note_id.as_str()).collect();
    assert_eq!(returned_ids, vec![second.id.as_str(), first.id.as_str()]);
    assert!(suggestions
        .iter()
        .all(|entry| entry.anchors.is_empty() && entry.category.is_none()));
}

#[test]
fn insert_note_after_reports_the_moved_successors_and_refuses_a_loop() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Placement").unwrap();
    let mut anchor = book.new_note(ObjectType::Note, "Anchor").unwrap();
    anchor.prior = Some(PriorEdge::starts_category("plumbing"));
    book.save_note(&anchor).unwrap();
    let mut successor = book.new_note(ObjectType::Note, "Successor").unwrap();
    successor.prior = Some(PriorEdge::follows(
        anchor.id.clone(),
        PriorKind::NewParagraph,
    ));
    book.save_note(&successor).unwrap();
    let capture = book.new_note(ObjectType::Note, "Capture").unwrap();
    book.save_note(&capture).unwrap();

    let result = insert_note_after_in_book(
        &book,
        capture.id.as_str(),
        anchor.id.as_str(),
        PriorKind::NewParagraph,
    )
    .unwrap();
    assert!(result.note.sorted);
    assert_eq!(result.repositioned_note_ids, vec![successor.id.to_string()]);
    assert!(result.warnings.is_empty());
    let moved_successor = book.store.read_note(&successor.id).unwrap();
    assert_eq!(
        moved_successor.prior.unwrap().target,
        PriorRef::Note(capture.id.clone())
    );

    // anchor → capture → successor: placing the anchor after the successor would loop.
    assert!(insert_note_after_in_book(
        &book,
        anchor.id.as_str(),
        successor.id.as_str(),
        PriorKind::NewParagraph,
    )
    .is_err());
}

#[test]
fn a_suggested_anchor_that_became_hidden_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Placement").unwrap();
    let mut anchor = book.new_note(ObjectType::Note, "Anchor").unwrap();
    anchor.prior = Some(PriorEdge::starts_category("plumbing"));
    book.save_note(&anchor).unwrap();
    assert!(refuse_gated_suggested_anchor(&book, anchor.id.as_str()).is_ok());

    anchor.metadata.lifecycle.hidden = true;
    book.save_note(&anchor).unwrap();
    assert!(refuse_gated_suggested_anchor(&book, anchor.id.as_str()).is_err());
}
