//! Privacy gate for the REST/MCP query helpers: only notes the default search corpus would contain
//! may leave the app through these read paths.

use super::*;
use crate::app::lifecycle::{
    request_deletion, set_category_exclude_from_search, set_category_hidden, set_category_private,
    set_note_archived, set_note_exclude_from_search, set_note_hidden,
};
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::model::ObjectType;

const SHARED_CATEGORY: &str = "science";

/// One served note plus one note per gate, all Core priority and in the same category, so every
/// list helper would return all of them if the gate were missing.
struct GatedBook {
    _dir: tempfile::TempDir,
    book: Book,
    served_id: String,
    gated_ids_by_reason: Vec<(&'static str, String)>,
}

fn create_core_note_in_shared_category(book: &Book, title: &str) -> String {
    create_core_note_in_categories(book, title, &[SHARED_CATEGORY])
}

fn create_core_note_in_categories(book: &Book, title: &str, categories: &[&str]) -> String {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.summary = format!("{title} summary");
    note.body = format!("{title} body");
    note.categories = categories.iter().map(|c| c.to_string()).collect();
    note.metadata.classification.priority = Priority::Core;
    book.save_note(&note).unwrap();
    note.id.as_str().to_string()
}

fn gated_book() -> GatedBook {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let served_id = create_core_note_in_shared_category(&book, "served");

    let excluded = create_core_note_in_shared_category(&book, "excluded");
    set_note_exclude_from_search(&book, &excluded, true).unwrap();
    let hidden = create_core_note_in_shared_category(&book, "hidden");
    set_note_hidden(&book, &hidden, true).unwrap();
    let archived = create_core_note_in_shared_category(&book, "archived");
    set_note_archived(&book, &archived, true).unwrap();
    let trashed = create_core_note_in_shared_category(&book, "trashed");
    request_deletion(&book, &trashed).unwrap();
    let locked = create_core_note_in_shared_category(&book, "locked");
    let key = set_book_pin(&book, "123456", None).unwrap();
    set_note_pin_locked(&book, &locked, true, &key).unwrap();
    // Category-level flags: the notes' own lifecycle flags stay untouched.
    let private_category =
        create_core_note_in_categories(&book, "private category", &[SHARED_CATEGORY, "diary"]);
    set_category_private(&book, "diary", true).unwrap();
    let hidden_category =
        create_core_note_in_categories(&book, "hidden category", &[SHARED_CATEGORY, "vault"]);
    set_category_hidden(&book, "vault", true).unwrap();
    let excluded_category =
        create_core_note_in_categories(&book, "excluded category", &[SHARED_CATEGORY, "journal"]);
    set_category_exclude_from_search(&book, "journal", true).unwrap();

    GatedBook {
        _dir: dir,
        book,
        served_id,
        gated_ids_by_reason: vec![
            ("excluded", excluded),
            ("hidden", hidden),
            ("archived", archived),
            ("trashed", trashed),
            ("locked", locked),
            ("private-category", private_category),
            ("hidden-category", hidden_category),
            ("excluded-category", excluded_category),
        ],
    }
}

fn assert_only_served(fixture: &GatedBook, notes: &[NoteDto], helper: &str) {
    let ids: Vec<&str> = notes.iter().map(|note| note.id.as_str()).collect();
    for (reason, gated_id) in &fixture.gated_ids_by_reason {
        assert!(
            !ids.contains(&gated_id.as_str()),
            "{helper} leaked a {reason} note"
        );
    }
    assert_eq!(ids, vec![fixture.served_id.as_str()], "{helper}");
}

#[test]
fn recent_notes_serves_only_searchable_notes() {
    let fixture = gated_book();
    let notes = recent_notes(&fixture.book, 50).unwrap();
    assert_only_served(&fixture, &notes, "recent_notes");
}

#[test]
fn core_notes_serves_only_searchable_notes() {
    let fixture = gated_book();
    let notes = core_notes(&fixture.book).unwrap();
    assert_only_served(&fixture, &notes, "core_notes");
}

#[test]
fn notes_by_category_serves_only_searchable_notes() {
    let fixture = gated_book();
    let notes = notes_by_category(&fixture.book, SHARED_CATEGORY).unwrap();
    assert_only_served(&fixture, &notes, "notes_by_category");
}

#[test]
fn served_note_by_id_hides_gated_notes_like_missing_ones() {
    let fixture = gated_book();
    let served = served_note_by_id(&fixture.book, &fixture.served_id).unwrap();
    assert_eq!(served.unwrap().id, fixture.served_id);
    for (reason, gated_id) in &fixture.gated_ids_by_reason {
        assert!(
            served_note_by_id(&fixture.book, gated_id)
                .unwrap()
                .is_none(),
            "served_note_by_id returned a {reason} note"
        );
    }
    let missing_id = crate::id::NoteId::generate("note", "missing")
        .as_str()
        .to_string();
    assert!(served_note_by_id(&fixture.book, &missing_id)
        .unwrap()
        .is_none());
    assert!(served_note_by_id(&fixture.book, "not a ulid")
        .unwrap()
        .is_none());
}
