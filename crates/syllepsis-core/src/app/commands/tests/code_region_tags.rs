//! Tags that older builds read out of code (`#include` in a fence) are cleaned up on the next
//! save, while categories the body still tags in prose are kept.

use super::*;

#[test]
fn save_drops_a_category_an_older_build_took_from_a_code_fence() {
    let (_dir, book) = book();
    let created = create_note(&book, ObjectType::Note, "c snippet", None).unwrap();
    let id = NoteId::parse(&created.id).unwrap();
    // What an older build stored: the fence's `#include` became a category.
    let mut stored = book.store.read_note(&id).unwrap();
    stored.body = "#real\n\n```c\n#include <stdio.h>\n```".into();
    stored.categories = vec!["real".into(), "include".into()];
    book.save_note(&stored).unwrap();

    let mut edit = get_note(&book, &created.id).unwrap();
    edit.body = format!("{}\n\nmore prose", edit.body);
    let saved = update_note(&book, edit).unwrap();

    assert_eq!(saved.categories, vec!["real".to_string()]);
}

#[test]
fn save_keeps_a_category_still_tagged_in_prose_even_if_code_also_mentions_it() {
    let (_dir, book) = book();
    let mut created = create_note(&book, ObjectType::Note, "mixed", None).unwrap();
    created.body = "#include is my tag\n\n```c\n#include <stdio.h>\n```".into();
    let saved = update_note(&book, created).unwrap();
    assert_eq!(saved.categories, vec!["include".to_string()]);

    let mut edit = saved.clone();
    edit.body = format!("{}\n\nmore", edit.body);
    let resaved = update_note(&book, edit).unwrap();

    assert_eq!(resaved.categories, vec!["include".to_string()]);
}
