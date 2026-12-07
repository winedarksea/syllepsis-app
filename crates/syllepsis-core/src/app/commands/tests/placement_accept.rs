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
