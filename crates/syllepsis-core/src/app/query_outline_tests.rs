//! The API outline: book order with gated notes skipped in place, withheld headings left out, and
//! sections with no served note dropped.

use super::*;
use crate::app::lifecycle::{
    set_category_hidden, set_category_private, set_note_exclude_from_search,
};
use crate::model::{Category, ObjectType, PriorEdge, PriorKind};

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Outline").unwrap();
    (dir, book)
}

fn write_category(book: &Book, name: &str, long_name: &str, level: u8) {
    let mut category = Category::new(name);
    category.long_name = long_name.to_string();
    category.heading_level = level;
    book.store.write_category(&category).unwrap();
}

fn add_note(book: &Book, title: &str, prior: Option<PriorEdge>, categories: &[&str]) -> Note {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.body = format!("{title} body text");
    note.prior = prior;
    note.categories = categories.iter().map(|name| name.to_string()).collect();
    book.save_note(&note).unwrap();
    note
}

fn follows(note: &Note) -> Option<PriorEdge> {
    Some(PriorEdge::follows(note.id.clone(), PriorKind::NewParagraph))
}

fn heading(level: u8, text: &str) -> OutlineEntry {
    OutlineEntry::Heading {
        level,
        text: text.to_string(),
    }
}

fn note_entry(note: &Note) -> OutlineEntry {
    OutlineEntry::Note {
        id: note.id.to_string(),
        title: note.title.clone(),
    }
}

#[test]
fn outline_lists_headings_and_titles_in_book_order_skipping_gated_notes_in_place() {
    let (_dir, book) = book();
    write_category(&book, "kitchen", "Kitchen", 1);
    let first = add_note(
        &book,
        "First",
        Some(PriorEdge::starts_category("kitchen")),
        &[],
    );
    let secret = add_note(&book, "Secret middle", follows(&first), &[]);
    let third = add_note(&book, "Third", follows(&secret), &[]);
    set_note_exclude_from_search(&book, secret.id.as_str(), true).unwrap();
    let unsorted = add_note(&book, "Unsorted capture", None, &[]);

    let outline = served_book_outline(&book).unwrap();
    assert_eq!(
        outline,
        vec![
            heading(1, "Kitchen"),
            note_entry(&first),
            note_entry(&third)
        ]
    );
    let text = serde_json::to_string(&outline).unwrap();
    assert!(!text.contains("Secret middle") && !text.contains(secret.id.as_str()));
    assert!(!text.contains(unsorted.id.as_str()));
    assert!(
        !text.contains("body text"),
        "the outline carries no note text"
    );
}

#[test]
fn outline_withholds_hidden_category_headings_and_sections_with_only_gated_notes() {
    let (_dir, book) = book();
    write_category(&book, "kitchen", "Kitchen", 1);
    write_category(&book, "drafts", "Draft Chapter", 1);
    write_category(&book, "diary", "Diary", 1);
    let kitchen_note = add_note(
        &book,
        "Sink",
        Some(PriorEdge::starts_category("kitchen")),
        &[],
    );
    let draft_note = add_note(
        &book,
        "Draft",
        Some(PriorEdge::starts_category("drafts")),
        &[],
    );
    let diary_note = add_note(
        &book,
        "Dear diary",
        Some(PriorEdge::starts_category("diary")),
        &["diary"],
    );
    set_category_hidden(&book, "drafts", true).unwrap();
    set_category_private(&book, "diary", true).unwrap();

    let outline = served_book_outline(&book).unwrap();
    assert!(outline.contains(&heading(1, "Kitchen")));
    assert!(outline.contains(&note_entry(&kitchen_note)));
    // A category-only `hidden` hides its name, not its notes.
    assert!(outline.contains(&note_entry(&draft_note)));
    let text = serde_json::to_string(&outline).unwrap();
    for withheld in [
        "Draft Chapter",
        "Diary",
        "Dear diary",
        diary_note.id.as_str(),
    ] {
        assert!(!text.contains(withheld), "outline named {withheld}");
    }
}
