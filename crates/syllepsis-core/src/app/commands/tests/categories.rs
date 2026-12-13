//! Book creation/rendering, category declaration and cleanup, stats, and listing.

use super::*;
use crate::model::FlexDate;
use chrono::NaiveDate;

#[test]
fn create_edit_and_render_a_book() {
    let (_dir, book) = book();
    create_category(&book, Category::new("intro")).unwrap();

    let mut a = create_note(&book, ObjectType::Note, "first", None).unwrap();
    a.body = "Opening line. #intro".into();
    a.prior = Some(PriorEdge::starts_category("intro"));
    a.sorted = true;
    let a = update_note_with_prior(&book, a).unwrap();
    // Inline #intro folded into categories.
    assert!(a.categories.contains(&"intro".to_string()));

    let view = book_view(&book).unwrap();
    assert!(matches!(view[0], RenderItem::Heading { .. }));
    let md = export_markdown(&book).unwrap();
    assert!(md.contains("Opening line."));
}

#[test]
fn editing_a_note_declares_its_inline_categories() {
    let (_dir, book) = book();
    // No categories declared yet.
    assert!(all_categories(&book).unwrap().is_empty());

    let mut note = create_note(&book, ObjectType::Note, "first", None).unwrap();
    note.body = "An idea worth keeping. #research".into();
    update_note_with_prior(&book, note).unwrap();

    // The inline #research tag should now be a declared category visible in the sidebar.
    let declared: Vec<String> = all_categories(&book)
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert!(declared.contains(&"research".to_string()));
}

#[test]
fn all_categories_hydrates_legacy_note_category_metadata() {
    let (_dir, book) = book();
    let mut tagged = book.new_note(ObjectType::Note, "tagged").unwrap();
    tagged.categories = vec!["legacy".into()];
    book.save_note(&tagged).unwrap();

    let mut sorted = book.new_note(ObjectType::Note, "sorted").unwrap();
    sorted.prior = Some(PriorEdge::starts_category("chapter"));
    book.save_note(&sorted).unwrap();

    assert!(book.store.read_category("legacy").is_err());
    assert!(book.store.read_category("chapter").is_err());

    let declared: Vec<String> = all_categories(&book)
        .unwrap()
        .into_iter()
        .map(|category| category.name)
        .collect();

    assert_eq!(declared, vec!["chapter".to_string(), "legacy".to_string()]);
    assert!(book.store.read_category("legacy").is_ok());
    assert!(book.store.read_category("chapter").is_ok());
    assert_eq!(book_stats(&book).unwrap().total_categories, 2);
}

#[test]
fn book_stats_computes_new_overview_counters() {
    let (_dir, book) = book();

    // Core-priority, AI-generated, uncategorized note with a body for word count.
    let mut core_note = create_note(&book, ObjectType::Note, "core", None).unwrap();
    core_note.body = "one two three four five".to_string();
    core_note.metadata.classification.priority = Priority::Core;
    core_note.metadata.authorship.ai_generated = true;
    update_note_with_prior(&book, core_note).unwrap();

    // Categorized note.
    let mut categorized = create_note(&book, ObjectType::Note, "categorized", None).unwrap();
    categorized.categories = vec!["science".into()];
    update_note_with_prior(&book, categorized).unwrap();

    // Overdue, not-done task.
    let mut overdue = create_note(&book, ObjectType::Note, "overdue", None).unwrap();
    overdue.metadata.dates.due = Some(FlexDate {
        date: NaiveDate::from_ymd_opt(2020, 1, 1),
        ..Default::default()
    });
    update_note_with_prior(&book, overdue).unwrap();

    // Trashed note: soft-deleted and pending purge, not merely scheduled to self-destruct.
    let trashed = create_note(&book, ObjectType::Note, "trashed", None).unwrap();
    crate::app::lifecycle::request_deletion(&book, &trashed.id).unwrap();

    let stats = book_stats(&book).unwrap();
    assert_eq!(stats.core_priority_notes, 1);
    assert_eq!(stats.ai_generated_notes, 1);
    assert_eq!(stats.scheduled_for_deletion, 1);
    assert_eq!(stats.overdue_tasks, 1);
    // core_note + overdue are uncategorized; categorized has a category; trashed is excluded entirely.
    assert_eq!(stats.uncategorized_notes, 2);
    assert_eq!(stats.created_this_week, 3);
    assert_eq!(stats.updated_this_week, 3);
    assert!(stats.avg_word_count > 0);
}

#[test]
fn list_notes_with_hidden_visibility_returns_only_hidden_notes() {
    let (_dir, book) = book();

    // Plain visible note.
    create_note(&book, ObjectType::Note, "visible", None).unwrap();

    // Hidden (private) note, still active (not pending deletion).
    let mut hidden = create_note(&book, ObjectType::Note, "hidden", None).unwrap();
    hidden.metadata.lifecycle.hidden = true;
    let hidden = update_note_with_prior(&book, hidden).unwrap();

    // Hidden note that is also pending deletion: excluded from the Hidden view.
    let mut hidden_trashed = create_note(&book, ObjectType::Note, "hidden_trashed", None).unwrap();
    hidden_trashed.metadata.lifecycle.hidden = true;
    let hidden_trashed = update_note_with_prior(&book, hidden_trashed).unwrap();
    crate::app::lifecycle::request_deletion(&book, &hidden_trashed.id).unwrap();

    let listed = list_notes_with_visibility(&book, NoteVisibility::Hidden).unwrap();
    let ids: Vec<&str> = listed.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, vec![hidden.id.as_str()]);
}

#[test]
fn auto_declaring_categories_preserves_existing_customizations() {
    let (_dir, book) = book();
    let mut custom = Category::new("research");
    custom.long_name = "Deep Research".into();
    custom.icon = Some("🔬".into());
    create_category(&book, custom).unwrap();

    let mut note = create_note(&book, ObjectType::Note, "first", None).unwrap();
    note.body = "More. #research".into();
    update_note_with_prior(&book, note).unwrap();

    let stored = book.store.read_category("research").unwrap();
    assert_eq!(stored.long_name, "Deep Research");
    assert_eq!(stored.icon.as_deref(), Some("🔬"));
}

#[test]
fn removing_the_last_inline_reference_prunes_default_category() {
    let (_dir, book) = book();
    let mut note = create_note(&book, ObjectType::Note, "first", None).unwrap();
    note.body = "Draft #ca".into();
    let mut note = update_note_with_prior(&book, note).unwrap();
    assert!(book.store.read_category("ca").is_ok());

    note.body = "Draft".into();
    let note = update_note_with_prior(&book, note).unwrap();

    assert!(!note.categories.contains(&"ca".to_string()));
    assert!(book.store.read_category("ca").is_err());
}

#[test]
fn cleanup_preserves_custom_empty_categories() {
    let (_dir, book) = book();
    let customizations = [
        {
            let mut category = Category::new("custom_name");
            category.long_name = "Custom Name".into();
            category
        },
        {
            let mut category = Category::new("icon");
            category.icon = Some("*".into());
            category
        },
        {
            let mut category = Category::new("location");
            category.location = Some("earth/47.6,-122.3".into());
            category
        },
        {
            let mut category = Category::new("region");
            category.region = Some(crate::model::SpatialRegion::SvgElement {
                element_id: "kitchen".into(),
            });
            category
        },
        {
            let mut category = Category::new("child");
            category.parent = Some("parent".into());
            category
        },
        {
            let mut category = Category::new("private");
            category.hidden = true;
            category
        },
    ];
    for category in customizations {
        create_category(&book, category).unwrap();
    }

    let mut note = create_note(&book, ObjectType::Note, "first", None).unwrap();
    note.body = "Trigger cleanup".into();
    update_note_with_prior(&book, note).unwrap();

    for name in [
        "custom_name",
        "icon",
        "location",
        "region",
        "child",
        "private",
    ] {
        assert!(book.store.read_category(name).is_ok(), "{name} was pruned");
    }
}

#[test]
fn delete_category_rejects_note_and_structure_references() {
    let (_dir, book) = book();
    create_category(&book, Category::new("used")).unwrap();
    let mut tagged = create_note(&book, ObjectType::Note, "tagged", None).unwrap();
    tagged.categories = vec!["used".into()];
    update_note_with_prior(&book, tagged).unwrap();

    assert!(matches!(
        delete_category(&book, "used").unwrap_err(),
        CoreError::InvalidBook(_)
    ));

    create_category(&book, Category::new("chapter")).unwrap();
    let mut sorted = create_note(&book, ObjectType::Note, "sorted", None).unwrap();
    sorted.prior = Some(PriorEdge::starts_category("chapter"));
    update_note_with_prior(&book, sorted).unwrap();

    assert!(matches!(
        delete_category(&book, "chapter").unwrap_err(),
        CoreError::InvalidBook(_)
    ));

    create_category(&book, Category::new("parent")).unwrap();
    let mut child = Category::new("child");
    child.parent = Some("parent".into());
    create_category(&book, child).unwrap();

    assert!(matches!(
        delete_category(&book, "parent").unwrap_err(),
        CoreError::InvalidBook(_)
    ));
}

#[test]
fn delete_category_allows_protected_empty_category() {
    let (_dir, book) = book();
    let mut category = Category::new("intentional");
    category.exclude_from_publish = true;
    create_category(&book, category).unwrap();

    delete_category(&book, "intentional").unwrap();

    assert!(book.store.read_category("intentional").is_err());
}
