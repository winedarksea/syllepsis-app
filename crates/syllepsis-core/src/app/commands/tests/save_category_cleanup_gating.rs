//! A save runs the unused-category cleanup (a store rescan plus a whole-book read) only when it
//! dropped a category reference; a text-only save stays a single-note write.

use super::*;
use crate::storage::store_change_log::StoreChangesSince;

fn declared_category_names(book: &Book) -> Vec<String> {
    book.store
        .categories()
        .unwrap()
        .into_iter()
        .map(|category| category.name)
        .collect()
}

#[test]
fn a_save_that_keeps_its_categories_records_no_book_wide_change() {
    let (_dir, book) = book();
    let mut note = create_note(&book, ObjectType::Note, "tagged", None).unwrap();
    note.body = "first draft #garden".into();
    let note = update_note(&book, note).unwrap();
    let cursor = book.store.change_log().cursor();

    let mut edited = note.clone();
    edited.body = "second draft, longer #garden".into();
    let outcome = update_note_deferring_category_cleanup(&book, edited).unwrap();

    assert!(!outcome.category_cleanup_needed);
    match book.store.change_log().changes_since(cursor).0 {
        StoreChangesSince::NoteUlids(ulids) => assert_eq!(ulids.len(), 1),
        StoreChangesSince::BookWide => panic!("a text-only save rescanned the whole store"),
    }
}

#[test]
fn removing_a_tag_flags_cleanup_and_the_deferred_pass_deletes_the_bare_category() {
    let (_dir, book) = book();
    let mut note = create_note(&book, ObjectType::Note, "typing", None).unwrap();
    // An autosave mid-word declares `#gar` before the word is finished.
    note.body = "a note about #gar".into();
    let note = update_note(&book, note).unwrap();
    assert!(declared_category_names(&book).contains(&"gar".to_string()));

    let mut finished = note.clone();
    finished.body = "a note about #garden".into();
    let outcome = update_note_deferring_category_cleanup(&book, finished).unwrap();

    assert!(outcome.category_cleanup_needed);
    assert!(declared_category_names(&book).contains(&"gar".to_string()));
    cleanup_unused_default_categories(&book).unwrap();
    let names = declared_category_names(&book);
    assert!(!names.contains(&"gar".to_string()), "{names:?}");
    assert!(names.contains(&"garden".to_string()), "{names:?}");
}

#[test]
fn update_note_still_cleans_up_inline_when_a_tag_is_removed() {
    let (_dir, book) = book();
    let mut note = create_note(&book, ObjectType::Note, "typing", None).unwrap();
    note.body = "draft #gar".into();
    let mut note = update_note(&book, note).unwrap();
    note.body = "draft #garden".into();
    update_note(&book, note).unwrap();

    assert!(!declared_category_names(&book).contains(&"gar".to_string()));
}

#[test]
fn an_editor_save_never_changes_the_stored_prior() {
    let (_dir, book) = book();
    create_category(&book, Category::new("chapter")).unwrap();
    let note = create_note(&book, ObjectType::Note, "opener", None).unwrap();
    let mut note = update_note_with_prior(
        &book,
        NoteDto {
            prior: Some(PriorEdge::starts_category("chapter")),
            ..note
        },
    )
    .unwrap();

    // A stale editor copy that still says "not in book" (or names another place) only saves text.
    note.prior = None;
    note.body = "edited".into();
    let outcome = update_note_deferring_category_cleanup(&book, note).unwrap();

    assert!(!outcome.category_cleanup_needed);
    assert_eq!(
        outcome.note.prior,
        Some(PriorEdge::starts_category("chapter"))
    );
    assert_eq!(outcome.note.body, "edited");
}
