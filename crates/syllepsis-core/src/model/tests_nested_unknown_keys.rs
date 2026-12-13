//! Unknown keys inside known nested sections (`metadata.lifecycle`, `metadata.dates.due`,
//! `prior.target`, ...) survive parsing, rewriting, and an editor save through the DTO.

use crate::app::dto::NoteDto;
use crate::markdown::frontmatter::{parse_note, serialize_note, split_frontmatter};
use crate::model::metadata::{FlexDate, LockMode, NoteOrigin, SourceOrigin};
use crate::model::{Note, ObjectType, PriorEdge};
use crate::storage::{layout, Book, NoteStore};

fn yaml(text: &str) -> serde_yaml::Value {
    serde_yaml::from_str(text).unwrap()
}

/// Insert `inserted` (already indented) directly below the first line equal to `anchor`.
fn insert_after_line(frontmatter: &str, anchor: &str, inserted: &str) -> String {
    let marker = format!("{anchor}\n");
    assert!(
        frontmatter.contains(&marker),
        "{anchor:?} not in {frontmatter}"
    );
    frontmatter.replacen(&marker, &format!("{marker}{inserted}"), 1)
}

/// A note whose lifecycle, due date, kanban, origin and origin source sections each carry a key
/// this build does not know, plus an unknown key inside `prior: target:`.
fn note_with_nested_unknown_keys() -> Note {
    let mut note = Note::new(ObjectType::Note, "Nested", "syllepsis_001");
    note.metadata.lifecycle.hidden = true;
    note.metadata.dates.due = Some(FlexDate {
        relative_days: Some(3),
        ..Default::default()
    });
    note.metadata.kanban.magnitude = Some(2);
    note.prior = Some(PriorEdge::starts_category("kitchen"));
    note.metadata.origin = NoteOrigin {
        source: Some(SourceOrigin {
            title: "Chen et al.".into(),
            page_start: Some(4),
            ..Default::default()
        }),
        ..Default::default()
    };
    let serialized = serialize_note(&note).unwrap();
    let (frontmatter, _) = split_frontmatter(&serialized).unwrap();
    let frontmatter = insert_after_line(
        &frontmatter,
        "  lifecycle:",
        "    snooze_until: 2027-01-01\n",
    );
    let frontmatter = insert_after_line(&frontmatter, "    due:", "      recurrence: weekly\n");
    let frontmatter = insert_after_line(&frontmatter, "  kanban:", "    swimlane: blocked\n");
    let frontmatter = insert_after_line(&frontmatter, "  target:", "    anchor: heading-2\n");
    let frontmatter = insert_after_line(&frontmatter, "  origin:", "    reviewed_by: sam\n");
    let frontmatter = insert_after_line(&frontmatter, "    source:", "      doi: 10.1/x\n");
    parse_note(&format!("---\n{frontmatter}---\nbody\n")).unwrap()
}

#[test]
fn nested_unknown_keys_survive_a_rewrite() {
    let parsed = note_with_nested_unknown_keys();
    assert_eq!(
        parsed.metadata.lifecycle.extra["snooze_until"],
        yaml("2027-01-01")
    );
    assert!(parsed.metadata.lifecycle.hidden);
    let due = parsed.metadata.dates.due.as_ref().unwrap();
    assert_eq!(due.extra["recurrence"], yaml("weekly"));
    assert_eq!(due.relative_days, Some(3));
    assert_eq!(parsed.metadata.kanban.extra["swimlane"], yaml("blocked"));
    assert_eq!(parsed.metadata.origin.extra["reviewed_by"], yaml("sam"));
    let source = parsed.metadata.origin.source.as_ref().unwrap();
    assert_eq!(source.extra["doi"], yaml("10.1/x"));
    assert_eq!(source.page_start, Some(4));
    // Known nested keys are never double-captured.
    assert!(!parsed.metadata.lifecycle.extra.contains_key("hidden"));
    assert!(parsed.metadata.extra.is_empty());
    // An unknown key inside `prior: target:` no longer makes the whole note unreadable.
    assert_eq!(parsed.prior, Some(PriorEdge::starts_category("kitchen")));

    let reparsed = parse_note(&serialize_note(&parsed).unwrap()).unwrap();
    assert_eq!(reparsed, parsed);
}

#[test]
fn editor_save_keeps_nested_unknown_keys_and_the_dto_never_carries_them() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let mut stored = note_with_nested_unknown_keys();
    stored.id = book.new_note(ObjectType::Note, "Nested").unwrap().id;
    std::fs::write(
        dir.path().join(layout::note_filename(&stored.id)),
        serialize_note(&stored).unwrap(),
    )
    .unwrap();
    book.store.refresh().unwrap();

    let dto = NoteDto::from_note(&book.store.read_note(&stored.id).unwrap());
    assert!(dto.metadata.lifecycle.extra.is_empty());
    assert!(dto.metadata.dates.due.as_ref().unwrap().extra.is_empty());
    assert!(dto.metadata.origin.extra.is_empty());
    assert!(dto
        .metadata
        .origin
        .source
        .as_ref()
        .unwrap()
        .extra
        .is_empty());
    let json = serde_json::to_string(&dto).unwrap();
    assert!(!json.contains("snooze_until"));
    assert!(!json.contains("doi"));

    // The client edits a field, and also tries to forge a nested unknown key.
    let mut edit: NoteDto = serde_json::from_str(&json).unwrap();
    edit.metadata.lifecycle.archived = true;
    edit.metadata.lifecycle.lock = LockMode::FactCheckGate;
    edit.metadata
        .kanban
        .extra
        .insert("forged".into(), yaml("yes"));
    // Origin is import-owned: a stale or crafted DTO can neither drop nor rewrite it.
    edit.metadata.origin = NoteOrigin::default();
    crate::app::commands::update_note(&book, edit).unwrap();

    let saved = book.store.read_note(&stored.id).unwrap();
    assert!(saved.metadata.lifecycle.archived);
    assert_eq!(saved.metadata.lifecycle.lock, LockMode::None);
    assert_eq!(
        saved.metadata.lifecycle.extra["snooze_until"],
        yaml("2027-01-01")
    );
    assert_eq!(
        saved.metadata.dates.due.as_ref().unwrap().extra["recurrence"],
        yaml("weekly")
    );
    assert_eq!(saved.metadata.kanban.extra["swimlane"], yaml("blocked"));
    assert!(!saved.metadata.kanban.extra.contains_key("forged"));
    assert_eq!(saved.metadata.origin.extra["reviewed_by"], yaml("sam"));
    let saved_source = saved.metadata.origin.source.as_ref().unwrap();
    assert_eq!(saved_source.title, "Chen et al.");
    assert_eq!(saved_source.extra["doi"], yaml("10.1/x"));
}
