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

#[test]
fn place_note_reports_moved_successors_and_matches_its_preview_in_the_book_view() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Placement").unwrap();
    book.store
        .write_category(&syllepsis_core::model::Category::new("plumbing"))
        .unwrap();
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
    let target = app::PlacementTarget::AfterNote {
        after_id: anchor.id.clone(),
        join: PriorKind::NewParagraph,
    };

    let preview = app::preview_note_placement(&book, &capture.id, &target, None).unwrap();
    let placement = app::place_note(&book, &capture.id, &target, None).unwrap();
    let result = place_note_result(&book, &capture.id, &placement).unwrap();
    assert!(result.note.sorted);
    assert_eq!(result.repositioned_note_ids, vec![successor.id.to_string()]);
    assert!(result.warnings.is_empty());
    let order: Vec<String> = app::book_order(&book)
        .unwrap()
        .into_iter()
        .map(|entry| entry.title)
        .collect();
    assert_eq!(order, vec!["Anchor", "Capture", "Successor"]);
    assert_eq!(preview.previous.unwrap().title, "Anchor");
    assert_eq!(preview.next.unwrap().title, "Successor");

    // Not in the book: refused as an anchor, with nothing written.
    let loose = book.new_note(ObjectType::Note, "Loose").unwrap();
    book.save_note(&loose).unwrap();
    let after_loose = app::PlacementTarget::AfterNote {
        after_id: loose.id.clone(),
        join: PriorKind::NewParagraph,
    };
    let refused = app::preview_note_placement(&book, &capture.id, &after_loose, None).unwrap();
    assert!(refused.refusal_reason.is_some());
    assert!(app::place_note(&book, &capture.id, &after_loose, None).is_err());
}

#[test]
fn placement_target_and_removal_scope_use_the_wire_shapes_the_frontend_sends() {
    let after_id = NoteId::generate("note", "anchor");
    let target: app::PlacementTarget = serde_json::from_value(serde_json::json!({
        "kind": "after_note", "after_id": after_id.as_str(), "join": "bullet_point"
    }))
    .unwrap();
    assert_eq!(
        target,
        app::PlacementTarget::AfterNote {
            after_id,
            join: PriorKind::BulletPoint
        }
    );
    let under: app::PlacementTarget = serde_json::from_value(serde_json::json!({
        "kind": "under_category", "category": "plumbing"
    }))
    .unwrap();
    assert_eq!(
        under,
        app::PlacementTarget::UnderCategory {
            category: "plumbing".into()
        }
    );
    let scope: app::RemovalScope =
        serde_json::from_value(serde_json::json!("this_note_and_following_in_chapter")).unwrap();
    assert_eq!(scope, app::RemovalScope::ThisNoteAndFollowingInChapter);
}
