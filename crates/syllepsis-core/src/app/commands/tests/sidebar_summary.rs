//! `sidebar_summary` must agree with the two commands it replaces in the sidebar refresh.

use super::*;
use crate::app::lifecycle::set_category_hide_tagged_notes;

fn note_with(book: &Book, title: &str, categories: &[&str], sorted_into: Option<&str>) {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = format!("{title}-BODY");
    note.categories = categories.iter().map(|c| c.to_string()).collect();
    note.prior = sorted_into.map(PriorEdge::starts_category);
    update_note(book, note).unwrap();
}

#[test]
fn sidebar_summary_matches_all_categories_and_the_unsorted_count() {
    let (_dir, book) = book();
    create_category(&book, Category::new("journal")).unwrap();
    note_with(&book, "loose", &[], None);
    note_with(&book, "tagged but unsorted", &["Garden"], None);
    note_with(&book, "placed", &["journal"], Some("journal"));
    note_with(&book, "private entry", &["journal"], None);
    set_category_hide_tagged_notes(&book, "journal", true).unwrap();

    let summary = sidebar_summary(&book).unwrap();

    let category_names = |categories: &[Category]| -> Vec<String> {
        categories
            .iter()
            .map(|category| category.name.clone())
            .collect()
    };
    let summary_categories: Vec<Category> = summary
        .categories
        .iter()
        .map(|listing| listing.category.clone())
        .collect();
    assert_eq!(
        category_names(&summary_categories),
        category_names(&all_categories(&book).unwrap())
    );
    assert_eq!(
        summary.unsorted_note_count,
        unsorted_notes(&book).unwrap().len()
    );
    // The hidden-tag note is withheld, and the tag-only "Garden" was declared by hydration.
    assert_eq!(summary.unsorted_note_count, 2);
    assert!(category_names(&summary_categories).contains(&"Garden".to_string()));
}
