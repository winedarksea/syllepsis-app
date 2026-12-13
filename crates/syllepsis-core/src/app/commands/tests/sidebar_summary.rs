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

#[test]
fn category_note_counts_roll_up_to_ancestors_once_and_skip_hidden_notes() {
    let (_dir, book) = book();
    create_category(&book, Category::new("house")).unwrap();
    let mut kitchen = Category::new("kitchen");
    kitchen.parent = Some("house".to_string());
    create_category(&book, kitchen).unwrap();
    let mut pantry = Category::new("pantry");
    pantry.parent = Some("kitchen".to_string());
    create_category(&book, pantry).unwrap();
    create_category(&book, Category::new("secret")).unwrap();
    create_category(&book, Category::new("empty")).unwrap();

    note_with(&book, "house only", &["house"], None);
    // Tagged in two descendants of `house`: counts once for `house` and once for `kitchen`.
    note_with(&book, "kitchen and pantry", &["kitchen", "pantry"], None);
    note_with(&book, "hidden by category", &["pantry", "secret"], None);
    set_category_hide_tagged_notes(&book, "secret", true).unwrap();
    let mut archived = create_note(&book, ObjectType::Note, "archived", None).unwrap();
    archived.categories = vec!["pantry".to_string()];
    archived.metadata.lifecycle.archived = true;
    update_note(&book, archived).unwrap();

    let counts = sidebar_summary(&book).unwrap().category_note_counts;

    assert_eq!(counts["house"], 2);
    assert_eq!(counts["kitchen"], 1);
    assert_eq!(counts["pantry"], 1);
    assert_eq!(counts["secret"], 0);
    assert_eq!(counts["empty"], 0);
}

#[test]
fn category_note_counts_survive_a_parent_cycle_and_skip_trashed_notes() {
    let (_dir, book) = book();
    // A hand-edited parent loop: counting must terminate and count each note once per name.
    let mut north = Category::new("north");
    north.parent = Some("south".to_string());
    create_category(&book, north).unwrap();
    let mut south = Category::new("south");
    south.parent = Some("north".to_string());
    create_category(&book, south).unwrap();
    note_with(&book, "in the loop", &["north"], None);
    let mut trashed = create_note(&book, ObjectType::Note, "trashed", None).unwrap();
    trashed.categories = vec!["north".to_string()];
    let trashed = update_note(&book, trashed).unwrap();
    crate::app::lifecycle::request_deletion(&book, &trashed.id).unwrap();

    let counts = sidebar_summary(&book).unwrap().category_note_counts;

    assert_eq!(counts["north"], 1);
    assert_eq!(counts["south"], 1);
}

#[test]
fn category_note_counts_include_a_tag_without_a_category_file() {
    let (_dir, book) = book();
    // Tag-only categories are declared by the summary's hydration, so they are counted too.
    note_with(&book, "garden note", &["Garden"], None);

    let counts = sidebar_summary(&book).unwrap().category_note_counts;

    assert_eq!(counts.get("Garden"), Some(&1));
}
