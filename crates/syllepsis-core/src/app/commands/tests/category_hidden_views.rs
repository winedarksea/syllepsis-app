//! Category privacy split (decision 8) in the note views: `hide_tagged_notes` hides tagged notes
//! like a note-level `hidden`; the category-only `hidden` leaves them visible.

use super::*;
use crate::app::lifecycle::{
    category_hidden_note_count, category_tagged_note_count, request_deletion, set_category_hidden,
    set_category_hide_tagged_notes,
};

fn tagged_note(book: &Book, title: &str, categories: &[&str]) -> String {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = format!("{title}-BODY");
    note.categories = categories.iter().map(|c| c.to_string()).collect();
    update_note_with_prior(book, note).unwrap().id
}

fn titles(notes: &[NoteDto]) -> Vec<String> {
    notes.iter().map(|note| note.title.clone()).collect()
}

fn book_view_bodies(book: &Book) -> Vec<String> {
    book_view(book)
        .unwrap()
        .into_iter()
        .filter_map(|item| match item {
            RenderItem::Note(note) => Some(note.body),
            RenderItem::Heading { .. } => None,
        })
        .collect()
}

fn sorted_tagged_note(book: &Book, title: &str, category: &str) {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = format!("{title}-BODY");
    note.categories = vec![category.to_string()];
    note.prior = Some(PriorEdge::starts_category(category));
    update_note_with_prior(book, note).unwrap();
}

#[test]
fn hide_tagged_notes_removes_notes_from_every_default_view_and_badges_them() {
    let (_dir, book) = book();
    create_category(&book, Category::new("journal")).unwrap();
    let mut dreams = Category::new("dreams");
    dreams.parent = Some("journal".into());
    create_category(&book, dreams).unwrap();
    tagged_note(&book, "public", &["garden"]);
    tagged_note(&book, "entry", &["journal"]);
    tagged_note(&book, "dream", &["dreams", "garden"]);
    sorted_tagged_note(&book, "chaptered", "journal");

    set_category_hide_tagged_notes(&book, "journal", true).unwrap();

    assert_eq!(titles(&list_notes(&book).unwrap()), vec!["public"]);
    assert_eq!(titles(&unsorted_notes(&book).unwrap()), vec!["public"]);
    assert!(book_view_bodies(&book).is_empty());
    assert!(export_markdown(&book)
        .unwrap()
        .find("chaptered-BODY")
        .is_none());

    let hidden = list_notes_with_visibility(&book, NoteVisibility::Hidden).unwrap();
    assert_eq!(titles(&hidden), vec!["chaptered", "dream", "entry"]);
    let dream = hidden.iter().find(|note| note.title == "dream").unwrap();
    assert_eq!(dream.hidden_by_categories, vec!["dreams".to_string()]);
    let entry = get_note(&book, &hidden[2].id).unwrap();
    assert_eq!(entry.hidden_by_categories, vec!["journal".to_string()]);
}

#[test]
fn category_only_hidden_flag_leaves_notes_in_the_views() {
    let (_dir, book) = book();
    create_category(&book, Category::new("drafts")).unwrap();
    let draft_id = tagged_note(&book, "draft", &["drafts"]);
    sorted_tagged_note(&book, "chaptered", "drafts");

    set_category_hidden(&book, "drafts", true).unwrap();

    assert_eq!(
        titles(&list_notes(&book).unwrap()),
        vec!["chaptered", "draft"]
    );
    assert_eq!(titles(&unsorted_notes(&book).unwrap()), vec!["draft"]);
    assert_eq!(book_view_bodies(&book), vec!["chaptered-BODY".to_string()]);
    assert!(list_notes_with_visibility(&book, NoteVisibility::Hidden)
        .unwrap()
        .is_empty());
    assert!(get_note(&book, &draft_id)
        .unwrap()
        .hidden_by_categories
        .is_empty());
}

#[test]
fn saving_a_note_into_a_note_hiding_category_reports_the_badge() {
    let (_dir, book) = book();
    create_category(&book, Category::new("vault")).unwrap();
    set_category_hide_tagged_notes(&book, "vault", true).unwrap();
    let mut note = create_note(&book, ObjectType::Note, "moved", None).unwrap();
    note.categories = vec!["vault".into()];
    let saved = update_note_with_prior(&book, note).unwrap();
    assert_eq!(saved.hidden_by_categories, vec!["vault".to_string()]);
}

#[test]
fn unreadable_category_hides_its_notes_in_the_views() {
    let (_dir, book) = book();
    create_category(&book, Category::new("broken")).unwrap();
    tagged_note(&book, "public", &["garden"]);
    tagged_note(&book, "unknown", &["broken"]);
    std::fs::write(
        crate::storage::layout::categories_dir(&book.root).join("broken.md"),
        "---\nhide_tagged_notes: [not a bool\n---\n",
    )
    .unwrap();

    assert_eq!(titles(&list_notes(&book).unwrap()), vec!["public"]);
    assert_eq!(titles(&unsorted_notes(&book).unwrap()), vec!["public"]);
}

#[test]
fn tagged_note_count_covers_subcategories_and_skips_trash_and_commentary() {
    let (_dir, book) = book();
    create_category(&book, Category::new("journal")).unwrap();
    let mut dreams = Category::new("dreams");
    dreams.parent = Some("journal".into());
    create_category(&book, dreams).unwrap();
    let entry = tagged_note(&book, "entry", &["journal"]);
    tagged_note(&book, "dream", &["dreams"]);
    tagged_note(&book, "other", &["garden"]);
    let trashed = tagged_note(&book, "trashed", &["journal"]);
    request_deletion(&book, &trashed).unwrap();
    crate::app::commentary::create_commentary(
        &book,
        &entry,
        crate::model::CommentaryKind::Proposal,
        "proposal",
    )
    .unwrap();

    assert_eq!(category_tagged_note_count(&book, "journal").unwrap(), 2);
    assert_eq!(category_tagged_note_count(&book, "dreams").unwrap(), 1);

    assert_eq!(category_hidden_note_count(&book, "journal").unwrap(), 0);
    set_category_hide_tagged_notes(&book, "journal", true).unwrap();
    // Direct tags only (the page for #dreams counts its own); trash is skipped.
    assert_eq!(category_hidden_note_count(&book, "journal").unwrap(), 1);
    assert_eq!(category_hidden_note_count(&book, "dreams").unwrap(), 1);
}

#[test]
fn self_hidden_category_loses_its_book_view_heading_but_keeps_its_notes() {
    let (_dir, book) = book();
    create_category(&book, Category::new("journal")).unwrap();
    let mut dreams = Category::new("dreams");
    dreams.parent = Some("journal".into());
    create_category(&book, dreams).unwrap();
    create_category(&book, Category::new("garden")).unwrap();
    sorted_tagged_note(&book, "entry", "journal");
    sorted_tagged_note(&book, "dream", "dreams");
    sorted_tagged_note(&book, "rose", "garden");

    set_category_hidden(&book, "journal", true).unwrap();

    let headings: Vec<String> = book_view(&book)
        .unwrap()
        .into_iter()
        .filter_map(|item| match item {
            RenderItem::Heading { category, .. } => Some(category),
            RenderItem::Note(_) => None,
        })
        .collect();
    // `dreams` is hidden through its ancestor.
    assert_eq!(headings, vec!["garden"]);
    let mut bodies = book_view_bodies(&book);
    bodies.sort();
    assert_eq!(bodies, vec!["dream-BODY", "entry-BODY", "rose-BODY"]);

    // Exports keep the heading, so journal's notes are never attributed to another chapter.
    let manuscript = export_markdown(&book).unwrap();
    assert!(manuscript.contains("journal"), "{manuscript}");
    assert!(manuscript.contains("dreams"), "{manuscript}");

    let hidden_in_lists: Vec<(String, bool)> = category_listings(&book)
        .unwrap()
        .into_iter()
        .map(|listing| (listing.category.name, listing.hidden_in_lists))
        .collect();
    assert_eq!(
        hidden_in_lists,
        vec![
            ("dreams".to_string(), true),
            ("garden".to_string(), false),
            ("journal".to_string(), true),
        ]
    );
}

#[test]
fn a_category_listing_sent_back_to_create_category_never_persists_hidden_in_lists() {
    let (_dir, book) = book();
    create_category(&book, Category::new("journal")).unwrap();
    let listing = category_listings(&book).unwrap().remove(0);
    // The frontend spreads the store's listing into the category it saves.
    let round_tripped: Category =
        serde_json::from_value(serde_json::to_value(&listing).unwrap()).unwrap();
    assert!(round_tripped.extra.contains_key("hidden_in_lists"));

    create_category(&book, round_tripped).unwrap();

    let stored = book.store.read_category("journal").unwrap();
    assert!(!stored.extra.contains_key("hidden_in_lists"), "{stored:?}");
}
