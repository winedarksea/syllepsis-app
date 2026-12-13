//! Bodyless listings: same notes and order as `list_notes`, nothing that leaks a locked body.

use super::*;
use crate::model::PriorKind;

#[test]
fn list_note_titles_matches_list_notes_order_and_carries_the_first_body_line() {
    let (_dir, book) = book();
    let mut beta = create_note(&book, ObjectType::Note, "Beta", None).unwrap();
    beta.body = "\n\n  first real line  \nsecond".into();
    update_note_with_prior(&book, beta).unwrap();
    let alpha = create_note(&book, ObjectType::Note, "alpha", None).unwrap();
    let mut trashed = create_note(&book, ObjectType::Note, "Gamma", None).unwrap();
    trashed.metadata.lifecycle.archived = true;
    update_note_with_prior(&book, trashed).unwrap();

    let titles = list_note_titles(&book).unwrap();
    let full: Vec<String> = list_notes(&book)
        .unwrap()
        .into_iter()
        .map(|n| n.id)
        .collect();

    let ids: Vec<String> = titles.iter().map(|entry| entry.id.clone()).collect();
    assert_eq!(ids, full);
    assert_eq!(titles[0].id, alpha.id);
    assert_eq!(titles[1].body_first_line, "first real line");
}

#[test]
fn list_note_titles_marks_pin_locked_notes_and_blanks_their_body_line() {
    use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
    let (_dir, book) = book();
    let mut locked = create_note(&book, ObjectType::Note, "Q3 plan", None).unwrap();
    locked.body = "secret first line".into();
    let locked = update_note_with_prior(&book, locked).unwrap();
    let open = create_note(&book, ObjectType::Note, "Open", None).unwrap();
    let key = set_book_pin(&book, "1234", None).unwrap();
    set_note_pin_locked(&book, &locked.id, true, &key).unwrap();

    let titles = list_note_titles(&book).unwrap();
    let locked_entry = titles.iter().find(|entry| entry.id == locked.id).unwrap();
    assert!(locked_entry.pin_locked);
    assert_eq!(locked_entry.body_first_line, "");
    let open_entry = titles.iter().find(|entry| entry.id == open.id).unwrap();
    assert!(!open_entry.pin_locked);
}

#[test]
fn book_order_matches_book_view_order_and_neighbors() {
    let (_dir, book) = book();
    create_category(&book, Category::new("chapter")).unwrap();
    let mut first = create_note(&book, ObjectType::Note, "Opening", None).unwrap();
    first.prior = Some(PriorEdge::starts_category("chapter"));
    first.summary = "line one\nline two".into();
    let first = update_note_with_prior(&book, first).unwrap();
    let mut second = create_note(&book, ObjectType::Note, "Middle", None).unwrap();
    second.prior = Some(PriorEdge::follows(
        NoteId::parse(&first.id).unwrap(),
        PriorKind::NewParagraph,
    ));
    let second = update_note_with_prior(&book, second).unwrap();
    let mut third = create_note(&book, ObjectType::Note, "Close", None).unwrap();
    third.prior = Some(PriorEdge::follows(
        NoteId::parse(&second.id).unwrap(),
        PriorKind::NewParagraph,
    ));
    let third = update_note_with_prior(&book, third).unwrap();
    create_note(&book, ObjectType::Note, "Unsorted", None).unwrap();

    let order = book_order(&book).unwrap();
    let book_view_ids: Vec<String> = book_view(&book)
        .unwrap()
        .into_iter()
        .filter_map(|item| match item {
            RenderItem::Note(note) => Some(note.id.to_string()),
            RenderItem::Heading { .. } => None,
        })
        .collect();

    let order_ids: Vec<String> = order.iter().map(|entry| entry.id.clone()).collect();
    assert_eq!(order_ids, book_view_ids);
    assert_eq!(
        order_ids,
        vec![first.id.clone(), second.id.clone(), third.id.clone()]
    );
    assert_eq!(order[0].title, "Opening");
    assert_eq!(order[0].summary, "line one");
    let neighbors = note_neighbors(&book, &second.id).unwrap();
    assert_eq!(neighbors.previous.unwrap().id, order[0].id);
    assert_eq!(neighbors.next.unwrap().id, order[2].id);
}

#[test]
fn a_body_preview_is_truncated_on_a_char_boundary_and_can_never_be_saved() {
    let (_dir, book) = book();
    let mut note = create_note(&book, ObjectType::Note, "Long", None).unwrap();
    note.body = "é".repeat(LIST_BODY_PREVIEW_MAX_CHARS + 50);
    update_note_with_prior(&book, note).unwrap();

    let preview = list_notes(&book)
        .unwrap()
        .into_iter()
        .next()
        .unwrap()
        .into_body_preview(LIST_BODY_PREVIEW_MAX_CHARS);
    assert_eq!(preview.body.chars().count(), LIST_BODY_PREVIEW_MAX_CHARS);
    assert!(preview.body_is_preview);

    let refused = update_note_with_prior(&book, preview.clone());
    assert!(
        matches!(refused, Err(CoreError::InvalidBook(_))),
        "{refused:?}"
    );
    let on_disk = get_note(&book, &preview.id).unwrap();
    assert_eq!(
        on_disk.body.chars().count(),
        LIST_BODY_PREVIEW_MAX_CHARS + 50
    );
}
