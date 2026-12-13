//! "Keep as reference" (`lifecycle.reference_only`) and the multi-select bulk "Add category".

use super::placement_fixtures::{chapter, note_at, opens};
use super::*;
use crate::app::lifecycle::{set_category_private, set_note_reference_only};
use crate::app::search::search;
use crate::app::search_cache::SearchCorpusCache;
use crate::search::SearchFilter;

fn note_file_path(book: &Book, note_id: &str) -> std::path::PathBuf {
    book.root
        .join(layout::note_filename(&NoteId::parse(note_id).unwrap()))
}

fn saved_note(book: &Book, title: &str, body: &str) -> NoteDto {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = body.to_string();
    update_note(book, note).unwrap()
}

#[test]
fn reference_only_note_leaves_to_place_and_the_badge_but_stays_listed_and_searchable() {
    let (_dir, book) = book();
    let waiting = saved_note(&book, "Waiting capture", "zephyrine draft");
    let reference = saved_note(&book, "Datasheet", "zephyrine reference figures");

    let kept = set_note_reference_only(&book, &reference.id, true).unwrap();
    assert!(kept.metadata.lifecycle.reference_only);

    let to_place_ids: Vec<String> = unsorted_notes(&book)
        .unwrap()
        .into_iter()
        .map(|note| note.id)
        .collect();
    assert_eq!(to_place_ids, vec![waiting.id.clone()]);
    assert_eq!(sidebar_summary(&book).unwrap().unsorted_note_count, 1);
    assert!(list_notes(&book)
        .unwrap()
        .iter()
        .any(|note| note.id == reference.id));
    let cache = SearchCorpusCache::default();
    let hits = search(&book, &cache, "zephyrine", &SearchFilter::default()).unwrap();
    assert!(hits.hits.iter().any(|hit| hit.note_id == reference.id));

    set_note_reference_only(&book, &reference.id, false).unwrap();
    assert_eq!(sidebar_summary(&book).unwrap().unsorted_note_count, 2);
}

#[test]
fn reference_only_is_written_only_when_set_and_survives_a_stale_editor_save() {
    let (_dir, book) = book();
    let loaded_by_editor = saved_note(&book, "Paper notes", "first draft");
    let note_file =
        || std::fs::read_to_string(note_file_path(&book, &loaded_by_editor.id)).unwrap();
    assert!(!note_file().contains("reference_only"));

    set_note_reference_only(&book, &loaded_by_editor.id, true).unwrap();
    assert!(note_file().contains("reference_only: true"));

    // The editor still holds the copy from before "Keep as reference" and autosaves a text edit.
    let mut stale_editor_save = loaded_by_editor.clone();
    stale_editor_save.body = "second draft".into();
    stale_editor_save.baseline_body = Some(loaded_by_editor.body.clone());
    let saved = update_note(&book, stale_editor_save).unwrap();
    assert_eq!(saved.body, "second draft");
    assert!(saved.metadata.lifecycle.reference_only);

    // Nor can an editor DTO set it: only the lifecycle command does.
    set_note_reference_only(&book, &loaded_by_editor.id, false).unwrap();
    let mut forged = saved.clone();
    forged.metadata.lifecycle.reference_only = true;
    forged.baseline_body = Some(saved.body.clone());
    assert!(
        !update_note(&book, forged)
            .unwrap()
            .metadata
            .lifecycle
            .reference_only
    );
    assert!(!note_file().contains("reference_only"));
}

#[test]
fn placing_a_reference_note_ends_keep_as_reference_so_removal_returns_it_to_to_place() {
    let (_dir, book) = book();
    chapter(&book, "acoustics");
    let anchor = note_at(&book, "Anchor", opens("acoustics"));
    let reference = note_at(&book, "Datasheet", None);
    set_note_reference_only(&book, reference.as_str(), true).unwrap();
    assert_eq!(sidebar_summary(&book).unwrap().unsorted_note_count, 0);

    let target = PlacementTarget::AfterNote {
        after_id: anchor,
        join: crate::model::PriorKind::NewParagraph,
    };
    place_note(&book, &reference, &target, None).unwrap();
    let placed = book.store.read_note(&reference).unwrap();
    assert!(placed.is_sorted());
    assert!(!placed.metadata.lifecycle.reference_only);

    remove_note_from_book(&book, &reference, RemovalScope::OnlyThisNote).unwrap();
    let removed = book.store.read_note(&reference).unwrap();
    assert!(removed.awaits_placement());
    assert_eq!(sidebar_summary(&book).unwrap().unsorted_note_count, 1);
}

#[test]
fn setting_reference_only_to_its_current_value_writes_nothing() {
    let (_dir, book) = book();
    let note = saved_note(&book, "Paper notes", "first draft");
    let note_path = note_file_path(&book, &note.id);
    let file_before = std::fs::read_to_string(&note_path).unwrap();

    let unchanged = set_note_reference_only(&book, &note.id, false).unwrap();
    assert_eq!(
        unchanged.metadata.dates.updated,
        note.metadata.dates.updated
    );
    assert_eq!(std::fs::read_to_string(&note_path).unwrap(), file_before);

    let kept = set_note_reference_only(&book, &note.id, true).unwrap();
    let file_when_kept = std::fs::read_to_string(&note_path).unwrap();
    let kept_again = set_note_reference_only(&book, &note.id, true).unwrap();
    assert_eq!(
        kept_again.metadata.dates.updated,
        kept.metadata.dates.updated
    );
    assert_eq!(std::fs::read_to_string(&note_path).unwrap(), file_when_kept);
}

#[test]
fn bulk_add_note_category_reports_every_note_and_keeps_going_past_a_failure() {
    let (_dir, book) = book();
    let first = saved_note(&book, "First", "body one");
    let already = saved_note(&book, "Already", "body two");
    add_note_category(&book, &NoteId::parse(&already.id).unwrap(), "acoustics").unwrap();
    let vanished = saved_note(&book, "Vanished", "body three");
    std::fs::remove_file(note_file_path(&book, &vanished.id)).unwrap();
    let last = saved_note(&book, "Last", "body four");

    let requested = vec![
        first.id.clone(),
        already.id.clone(),
        vanished.id.clone(),
        "not-a-note-id".to_string(),
        last.id.clone(),
    ];
    let report = bulk_add_note_category(&book, &requested, "acoustics").unwrap();

    let outcomes: Vec<(&str, &BulkCategoryNoteOutcome)> = report
        .notes
        .iter()
        .map(|entry| (entry.note_id.as_str(), &entry.outcome))
        .collect();
    assert_eq!(
        outcomes.len(),
        requested.len(),
        "one entry per requested note"
    );
    assert_eq!(
        outcomes[0],
        (first.id.as_str(), &BulkCategoryNoteOutcome::Added)
    );
    assert_eq!(
        outcomes[1],
        (already.id.as_str(), &BulkCategoryNoteOutcome::AlreadyTagged)
    );
    assert!(matches!(
        outcomes[2].1,
        BulkCategoryNoteOutcome::Failed { .. }
    ));
    assert!(matches!(
        outcomes[3].1,
        BulkCategoryNoteOutcome::Failed { .. }
    ));
    assert_eq!(
        outcomes[4],
        (last.id.as_str(), &BulkCategoryNoteOutcome::Added)
    );
    assert!(report.notes[2].note.is_none());
    assert_eq!(
        report.written_note_ids().collect::<Vec<_>>(),
        vec![first.id.as_str(), last.id.as_str()]
    );

    let stored_last = book
        .store
        .read_note(&NoteId::parse(&last.id).unwrap())
        .unwrap();
    assert_eq!(stored_last.categories, vec!["acoustics".to_string()]);
    assert_eq!(
        stored_last.body, "body four",
        "only the category list changes"
    );
}

#[test]
fn bulk_add_note_category_refuses_an_unusable_category_before_writing_anything() {
    let (_dir, book) = book();
    let note = saved_note(&book, "Loose", "body");
    create_category(&book, Category::new("diary")).unwrap();
    set_category_private(&book, "diary", true).unwrap();

    assert!(bulk_add_note_category(&book, std::slice::from_ref(&note.id), "two words").is_err());
    assert!(bulk_add_note_category(&book, std::slice::from_ref(&note.id), "diary").is_err());
    let stored = book
        .store
        .read_note(&NoteId::parse(&note.id).unwrap())
        .unwrap();
    assert!(stored.categories.is_empty());
}
