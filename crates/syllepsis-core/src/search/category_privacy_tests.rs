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
    diary.hide_tagged_notes = true;
    let flags = CategoryPrivacyFlags::from_categories(&[diary]);
    let note = note_in(&["diary"]);

    assert!(!flags.note_matches_visibility(&note, NoteVisibility::Active));
    assert!(!flags.note_matches_visibility(&note, NoteVisibility::Archived));
    assert!(!flags.note_matches_visibility(&note, NoteVisibility::Trash));
    assert!(flags.note_matches_visibility(&note, NoteVisibility::Hidden));
    assert!(!flags.note_is_searchable_by_default(&note));
    // A category hides its notes everywhere: no index rows or sidecars, not even for Hidden mode.
    assert!(!flags.note_may_have_search_artifacts(&note));
    assert!(!flags.note_is_searchable_in(&note, NoteVisibility::Hidden));
}

#[test]
fn category_only_hidden_flag_leaves_its_notes_visible() {
    let mut diary = category("diary", None);
    diary.hidden = true;
    let categories = vec![diary, category("dreams", Some("diary"))];
    let flags = CategoryPrivacyFlags::from_categories(&categories);
    let note = note_in(&["diary"]);

    assert!(flags.hides_category("diary"));
    assert!(
        flags.hides_category("dreams"),
        "a subcategory of a hidden chapter is hidden too"
    );
    assert!(!flags.hides_note(&note));
    assert!(!flags.hides_notes_tagged("diary"));
    assert!(flags.note_matches_visibility(&note, NoteVisibility::Active));
    assert!(flags.note_is_searchable_by_default(&note));
    assert!(flags.categories_hiding_note(&note).is_empty());
    // The API still must not name a hidden category.
    assert!(flags.withholds_category_from_api("diary"));
}

#[test]
fn hide_tagged_notes_is_inherited_and_names_the_hiding_categories() {
    let mut journal = category("journal", None);
    journal.hide_tagged_notes = true;
    let categories = vec![
        journal,
        category("dreams", Some("journal")),
        category("garden", None),
    ];
    let flags = CategoryPrivacyFlags::from_categories(&categories);
    let note = note_in(&["garden", "dreams"]);

    assert!(flags.hides_note(&note));
    assert_eq!(
        flags.categories_hiding_note(&note),
        vec!["dreams".to_string()]
    );
    assert!(
        !flags.hides_category("journal"),
        "hiding notes does not hide the category itself"
    );
    assert!(flags.withholds_category_from_api("dreams"));
}

#[test]
fn unreadable_category_hides_its_notes_and_itself() {
    let categories = vec![category("child", Some("broken"))];
    let unreadable: HashSet<String> = HashSet::from(["broken".to_string()]);
    let flags =
        CategoryPrivacyFlags::from_categories_and_unreadable_names(&categories, &unreadable);

    for name in ["broken", "child"] {
        let note = note_in(&[name]);
        assert!(flags.hides_note(&note), "{name}");
        assert!(flags.excludes_note_from_search(&note), "{name}");
        assert!(flags.hides_category(name), "{name}");
        assert_eq!(flags.categories_hiding_note(&note), vec![name.to_string()]);
    }
}
