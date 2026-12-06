use super::*;
use crate::model::ObjectType;

fn note_in(categories: &[&str]) -> Note {
    let mut note = Note::new(ObjectType::Note, "n", "1");
    note.categories = categories.iter().map(|c| c.to_string()).collect();
    note
}

fn category(name: &str, parent: Option<&str>) -> Category {
    let mut category = Category::new(name);
    category.parent = parent.map(str::to_string);
    category
}

#[test]
fn search_exclusion_is_inherited_by_subcategories_and_cycles_terminate() {
    let mut journal = category("journal", None);
    journal.exclude_from_search = true;
    let categories = vec![
        journal,
        category("dreams", Some("journal")),
        category("garden", None),
        category("loop_a", Some("loop_b")),
        category("loop_b", Some("loop_a")),
    ];
    let flags = CategoryPrivacyFlags::from_categories(&categories);

    assert!(flags.excludes_note_from_search(&note_in(&["journal"])));
    assert!(flags.excludes_note_from_search(&note_in(&["garden", "dreams"])));
    assert!(!flags.excludes_note_from_search(&note_in(&["garden"])));
    assert!(!flags.excludes_note_from_search(&note_in(&["loop_a"])));
    assert!(!flags.note_may_have_search_artifacts(&note_in(&["dreams"])));
    assert!(flags.note_may_have_search_artifacts(&note_in(&["garden"])));
    assert!(!flags.hides_note(&note_in(&["journal"])));
}

#[test]
fn category_hidden_note_is_visible_only_in_the_hidden_mode() {
    let mut diary = category("diary", None);
    diary.hidden = true;
    let flags = CategoryPrivacyFlags::from_categories(&[diary]);
    let note = note_in(&["diary"]);

    assert!(!flags.note_matches_visibility(&note, NoteVisibility::Active));
    assert!(!flags.note_matches_visibility(&note, NoteVisibility::Archived));
    assert!(!flags.note_matches_visibility(&note, NoteVisibility::Trash));
    assert!(flags.note_matches_visibility(&note, NoteVisibility::Hidden));
    assert!(!flags.note_is_searchable_by_default(&note));
    // Hiding is a view scope, not a search opt-out: the note may still be indexed for Hidden mode.
    assert!(flags.note_may_have_search_artifacts(&note));
}
