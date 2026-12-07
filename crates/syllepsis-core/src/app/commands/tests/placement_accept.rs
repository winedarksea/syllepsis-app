//! Accepting a placement suggestion's category: only the category list changes.

use super::*;

#[test]
fn add_note_category_tags_from_disk_once_and_rejects_bad_names() {
    let (_dir, book) = book();
    let mut note = create_note(&book, ObjectType::Note, "Sink", None).unwrap();
    note.body = "stored body".into();
    let saved = update_note(&book, note).unwrap();
    let note_id = NoteId::parse(&saved.id).unwrap();

    let tagged = add_note_category(&book, &note_id, "plumbing").unwrap();
    assert_eq!(tagged.categories, vec!["plumbing".to_string()]);
    assert_eq!(tagged.body, "stored body");
    let again = add_note_category(&book, &note_id, "plumbing").unwrap();
    assert_eq!(again.categories, vec!["plumbing".to_string()]);
    assert_eq!(
        again.metadata.dates.updated, tagged.metadata.dates.updated,
        "already tagged: nothing is written"
    );

    assert!(add_note_category(&book, &note_id, "").is_err());
    assert!(add_note_category(&book, &note_id, "two words").is_err());
}

#[test]
fn add_note_category_refuses_withheld_categories_and_declares_new_ones() {
    use crate::app::lifecycle::{
        set_category_exclude_from_search, set_category_hidden, set_category_hide_tagged_notes,
    };
    let (_dir, book) = book();
    let saved = create_note(&book, ObjectType::Note, "Sink", None).unwrap();
    let note_id = NoteId::parse(&saved.id).unwrap();
    for (name, withhold) in [
        (
            "hiddencat",
            set_category_hidden as fn(&Book, &str, bool) -> CoreResult<()>,
        ),
        ("hidesnotes", set_category_hide_tagged_notes),
        ("nosearch", set_category_exclude_from_search),
    ] {
        book.store.write_category(&Category::new(name)).unwrap();
        withhold(&book, name, true).unwrap();
        assert!(add_note_category(&book, &note_id, name).is_err(), "{name}");
    }
    assert!(book
        .store
        .read_note(&note_id)
        .unwrap()
        .categories
        .is_empty());

    add_note_category(&book, &note_id, "plumbing").unwrap();
    assert!(book
        .store
        .categories()
        .unwrap()
        .iter()
        .any(|category| category.name == "plumbing"));
}

#[test]
fn add_note_category_keeps_a_pin_locked_notes_ciphertext() {
    use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
    let (_dir, book) = book();
    let mut note = create_note(&book, ObjectType::Note, "Diary", None).unwrap();
    note.body = "secret body".into();
    let saved = update_note(&book, note).unwrap();
    let key = set_book_pin(&book, "1234", None).unwrap();
    set_note_pin_locked(&book, &saved.id, true, &key).unwrap();
    let note_id = NoteId::parse(&saved.id).unwrap();
    let locked = book.store.read_note(&note_id).unwrap();

    add_note_category(&book, &note_id, "journal").unwrap();
    let tagged = book.store.read_note(&note_id).unwrap();
    assert_eq!(tagged.categories, vec!["journal".to_string()]);
    assert_eq!(tagged.body, locked.body);
    assert_eq!(tagged.summary, locked.summary);
    assert_eq!(tagged.encryption, locked.encryption);
}
