//! Bodyless listings: same notes and order as `list_notes`, nothing that leaks a locked body.

use super::*;

#[test]
fn list_note_titles_matches_list_notes_order_and_carries_the_first_body_line() {
    let (_dir, book) = book();
    let mut beta = create_note(&book, ObjectType::Note, "Beta", None).unwrap();
    beta.body = "\n\n  first real line  \nsecond".into();
    update_note(&book, beta).unwrap();
    let alpha = create_note(&book, ObjectType::Note, "alpha", None).unwrap();
    let mut trashed = create_note(&book, ObjectType::Note, "Gamma", None).unwrap();
    trashed.metadata.lifecycle.archived = true;
    update_note(&book, trashed).unwrap();

    let titles = list_note_titles(&book).unwrap();
    let full: Vec<String> = list_notes(&book).unwrap().into_iter().map(|n| n.id).collect();

    let ids: Vec<String> = titles.iter().map(|entry| entry.id.clone()).collect();
    assert_eq!(ids, full);
    assert_eq!(titles[0].id, alpha.id);
    assert_eq!(titles[1].body_first_line, "first real line");
}
