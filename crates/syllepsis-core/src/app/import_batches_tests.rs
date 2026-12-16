//! Import review progress is read from note state: each way of reviewing counts, undoing it
//! un-counts it, notes outside the default views are left out, and batches sort newest first.

use chrono::TimeZone;

use super::*;
use crate::app::lifecycle::{
    request_deletion, restore_note, set_note_hidden, set_note_reference_only,
};
use crate::model::{ImportBatchOrigin, NoteOrigin, ObjectType, PriorEdge};
use crate::search::overlap_test_support::body_of_paragraphs;

const FIRST_BATCH_ID: &str = "01jf3k6w0000000000000000aa";
const SECOND_BATCH_ID: &str = "01jf3k6w0000000000000000bb";

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Import review").unwrap();
    (dir, book)
}

fn batch_origin(batch_id: &str, label: &str, imported_day: u32) -> NoteOrigin {
    NoteOrigin {
        import_batch: Some(ImportBatchOrigin {
            id: batch_id.to_string(),
            label: label.to_string(),
            imported_at: Some(
                Utc.with_ymd_and_hms(2026, 12, imported_day, 9, 0, 0)
                    .unwrap(),
            ),
            extra: Default::default(),
        }),
        ..Default::default()
    }
}

fn imported_note(book: &Book, batch_id: &str, title: &str, body: &str) -> Note {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.body = body.to_string();
    note.metadata.origin = batch_origin(batch_id, "journal.md", 10);
    book.save_note(&note).unwrap();
    note
}

fn summaries(book: &Book) -> Vec<ImportBatchSummary> {
    import_batches(book, &SearchCorpusCache::default()).unwrap()
}

fn only_batch(book: &Book) -> ImportBatchSummary {
    let mut all = summaries(book);
    assert_eq!(all.len(), 1, "expected one batch, got {all:?}");
    all.remove(0)
}

#[test]
fn each_way_of_reviewing_counts_and_hand_written_notes_are_not_a_batch() {
    let (_dir, book) = book();
    let mut placed = imported_note(&book, FIRST_BATCH_ID, "Placed", "Placed text.");
    let reference = imported_note(&book, FIRST_BATCH_ID, "Reference", "Reference text.");
    let trashed = imported_note(&book, FIRST_BATCH_ID, "Trashed", "Trashed text.");
    let mut merged = imported_note(&book, FIRST_BATCH_ID, "Merged", "Merged text.");
    let mut waiting = imported_note(&book, FIRST_BATCH_ID, "Waiting", "Waiting text.");
    imported_note(&book, FIRST_BATCH_ID, "Uncategorized", "Waiting too.");
    let mut hand_written = book.new_note(ObjectType::Note, "Mine").unwrap();
    hand_written.body = "Not imported.".into();
    book.save_note(&hand_written).unwrap();

    placed.prior = Some(PriorEdge::starts_category("chapter"));
    book.save_note(&placed).unwrap();
    set_note_reference_only(&book, reference.id.as_str(), true).unwrap();
    request_deletion(&book, trashed.id.as_str()).unwrap();
    merged.metadata.lifecycle.marked_for_deletion_at = Some(Utc::now());
    merged.metadata.lifecycle.merged_into = Some(waiting.id.clone());
    book.save_note(&merged).unwrap();
    waiting.categories = vec!["trials".into()];
    book.save_note(&waiting).unwrap();

    let batch = only_batch(&book);
    assert_eq!(batch.id, FIRST_BATCH_ID);
    assert_eq!(batch.label, "journal.md");
    assert_eq!(batch.total_count, 6);
    assert_eq!(batch.reviewed_count, 4);
    assert_eq!(
        batch.reviewed,
        ImportBatchReviewedCounts {
            placed_in_book: 1,
            kept_as_reference: 1,
            merged_into_another_note: 1,
            trashed: 1,
        }
    );
    // Only the waiting notes count toward Uncategorized: "Uncategorized" has none, "Waiting" has one.
    assert_eq!(batch.uncategorized_count, 1);
}

#[test]
fn undoing_a_review_takes_it_back_out_of_the_count() {
    let (_dir, book) = book();
    let note = imported_note(&book, FIRST_BATCH_ID, "Trial 1", "Trial text.");
    request_deletion(&book, note.id.as_str()).unwrap();
    assert_eq!(only_batch(&book).reviewed_count, 1);

    restore_note(&book, note.id.as_str()).unwrap();
    let batch = only_batch(&book);
    assert_eq!((batch.reviewed_count, batch.total_count), (0, 1));
}

#[test]
fn notes_outside_the_default_views_are_left_out_of_every_count() {
    let (_dir, book) = book();
    imported_note(&book, FIRST_BATCH_ID, "Shown", "Shown text.");
    let private = imported_note(&book, FIRST_BATCH_ID, "Private", "Private text.");
    set_note_hidden(&book, private.id.as_str(), true).unwrap();

    let batch = only_batch(&book);
    assert_eq!(batch.total_count, 1);
    assert_eq!(batch.uncategorized_count, 1);
}

#[test]
fn batches_list_newest_first_and_keep_the_earliest_import_time() {
    let (_dir, book) = book();
    let mut older = book.new_note(ObjectType::Note, "Older").unwrap();
    older.body = "Older.".into();
    older.metadata.origin = batch_origin(FIRST_BATCH_ID, "older.pdf", 2);
    book.save_note(&older).unwrap();
    for (title, day) in [("Retry", 9), ("Newer", 8)] {
        let mut newer = book.new_note(ObjectType::Note, title).unwrap();
        newer.body = format!("{title}.");
        newer.metadata.origin = batch_origin(SECOND_BATCH_ID, "newer.md", day);
        book.save_note(&newer).unwrap();
    }

    let all = summaries(&book);
    let ids: Vec<&str> = all.iter().map(|batch| batch.id.as_str()).collect();
    assert_eq!(ids, vec![SECOND_BATCH_ID, FIRST_BATCH_ID]);
    // A retry stamps a later time on the notes it saves; the batch keeps when it started.
    assert_eq!(
        all[0].imported_at,
        Some(Utc.with_ymd_and_hms(2026, 12, 8, 9, 0, 0).unwrap())
    );
}

#[test]
fn an_imported_note_repeating_another_note_is_a_possible_repeat() {
    let (_dir, book) = book();
    let mut existing = book.new_note(ObjectType::Note, "Existing").unwrap();
    existing.body = body_of_paragraphs(0..20);
    book.save_note(&existing).unwrap();
    let repeat = imported_note(&book, FIRST_BATCH_ID, "Repeat", &body_of_paragraphs([4, 5]));
    imported_note(&book, FIRST_BATCH_ID, "New", &body_of_paragraphs(400..402));

    let batch = only_batch(&book);
    assert_eq!(batch.possible_repeats.len(), 1);
    let possible_repeat = &batch.possible_repeats[0];
    assert_eq!(possible_repeat.note_id, repeat.id.to_string());
    assert_eq!(possible_repeat.match_note_id, existing.id.to_string());
    assert_eq!(possible_repeat.match_title, "Existing");
    assert_eq!(possible_repeat.match_import_label, None);
    assert_eq!(
        possible_repeat.relation,
        Some(WordingRelation::ContainedText)
    );
}

#[test]
fn two_imported_notes_repeating_each_other_are_listed_once_with_the_number_that_differs() {
    let (_dir, book) = book();
    let shared = body_of_paragraphs(0..3);
    let first = imported_note(
        &book,
        FIRST_BATCH_ID,
        "First",
        &format!("{shared}\n\nThe listener turned 10° to the left."),
    );
    let second = imported_note(
        &book,
        FIRST_BATCH_ID,
        "Second",
        &format!("{shared}\n\nThe listener turned 20° to the left."),
    );

    let batch = only_batch(&book);
    assert_eq!(batch.possible_repeats.len(), 1);
    let pair = &batch.possible_repeats[0];
    assert!(pair.match_is_same_pair);
    assert_eq!(pair.relation, Some(WordingRelation::DifferentValues));
    let mut pair_ids = [pair.note_id.clone(), pair.match_note_id.clone()];
    pair_ids.sort();
    let mut expected_ids = [first.id.to_string(), second.id.to_string()];
    expected_ids.sort();
    assert_eq!(pair_ids, expected_ids);
    let difference = pair.difference.as_ref().unwrap();
    let mut values = [difference.own_text.as_str(), difference.other_text.as_str()];
    values.sort();
    assert_eq!(values, ["10°", "20°"]);

    // Deciding about one leaves the other as a repeat of a note already dealt with.
    set_note_reference_only(&book, first.id.as_str(), true).unwrap();
    let batch = only_batch(&book);
    assert_eq!(batch.possible_repeats.len(), 1);
    assert_eq!(batch.possible_repeats[0].note_id, second.id.to_string());
    assert!(!batch.possible_repeats[0].match_is_same_pair);
}

#[test]
fn a_reviewed_note_is_no_longer_a_possible_repeat() {
    let (_dir, book) = book();
    let mut existing = book.new_note(ObjectType::Note, "Existing").unwrap();
    existing.body = body_of_paragraphs(0..20);
    book.save_note(&existing).unwrap();
    let repeat = imported_note(&book, FIRST_BATCH_ID, "Repeat", &body_of_paragraphs([4, 5]));
    set_note_reference_only(&book, repeat.id.as_str(), true).unwrap();

    assert!(only_batch(&book).possible_repeats.is_empty());
}
