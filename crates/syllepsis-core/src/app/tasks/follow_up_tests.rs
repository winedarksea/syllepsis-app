//! Finish-with-follow-up: write order, retry safety and the original's untouched body.

use std::cell::Cell;

use super::*;
use crate::app::commands::{create_note, update_note};
use crate::storage::layout;

pub(super) const TASK_BODY: &str = "- [x] Collect trial errors\n- [ ] Plot error by elevation\n\
                         - [ ] Draft paragraph\n- [-] Dropped idea\n";
pub(super) const TODAY: &str = "2026-07-04";
const FOLLOW_UP_ULID: &str = "01jf0000000000000000000001";

pub(super) fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Follow-ups").unwrap();
    (dir, book)
}

pub(super) fn saved_task(book: &Book) -> NoteDto {
    let mut note = create_note(book, ObjectType::Note, "Elevation write-up", None).unwrap();
    note.body = TASK_BODY.to_string();
    note.categories = vec!["analysis".to_string()];
    note.metadata.classification.kind = ClassificationKind::Todo;
    update_note(book, note).unwrap()
}

pub(super) fn request(original_id: &str) -> FinishTaskWithFollowUpRequest {
    FinishTaskWithFollowUpRequest {
        original_id: original_id.to_string(),
        follow_up_ulid: FOLLOW_UP_ULID.to_string(),
        follow_up_title: "Elevation write-up, part 2".to_string(),
        carried_items: vec!["Draft paragraph".to_string()],
        new_items: vec!["Ask for review".to_string(), "  ".to_string()],
        categories: vec!["analysis".to_string()],
        today_date: TODAY.to_string(),
        links_saved_follow_up_only: false,
    }
}

pub(super) fn stored_file(book: &Book, id: &str) -> Vec<u8> {
    let note_id = NoteId::parse(id).unwrap();
    std::fs::read(book.root.join(layout::note_filename(&note_id))).unwrap()
}

fn notes_linking_back_to(book: &Book, original_id: &str) -> usize {
    let original_ulid = NoteId::parse(original_id).unwrap().ulid().to_string();
    book.store
        .read_all_notes()
        .unwrap()
        .iter()
        .filter(|note| linked_note_ulids(&note.body).contains(&original_ulid))
        .count()
}

#[test]
fn finish_with_follow_up_creates_a_linked_todo_then_closes_the_original_with_its_body_intact() {
    let (_dir, book) = book();
    let task = saved_task(&book);

    let outcome = finish_task_with_follow_up(&book, request(&task.id)).unwrap();

    assert!(!outcome.reused_existing_follow_up);
    assert_eq!(outcome.original.metadata.status, Some(NoteStatus::Done));
    assert_eq!(
        outcome
            .original
            .metadata
            .dates
            .completed
            .as_ref()
            .unwrap()
            .date,
        Some(parse_client_local_date(TODAY).unwrap())
    );
    assert_eq!(
        outcome.original.body, TASK_BODY,
        "the original keeps every item"
    );
    let follow_up = &outcome.follow_up;
    assert!(follow_up.id.ends_with(FOLLOW_UP_ULID));
    assert_eq!(follow_up.title, "Elevation write-up, part 2");
    assert_eq!(follow_up.categories, vec!["analysis".to_string()]);
    assert_eq!(
        follow_up.metadata.classification.kind,
        ClassificationKind::Todo
    );
    assert_eq!(
        follow_up.body,
        format!(
            "- [ ] Draft paragraph\n- [ ] Ask for review\n\nFollow-up to \
             [Elevation write-up](syllepsis://note/{})\n",
            task.id
        )
    );
    let stored_original = book
        .store
        .read_note(&NoteId::parse(&task.id).unwrap())
        .unwrap();
    assert_eq!(stored_original.metadata.status, Some(NoteStatus::Done));
    assert_eq!(stored_original.body, TASK_BODY);
}

#[test]
fn follow_up_retry_with_the_same_ulid_reuses_the_first_follow_up_instead_of_creating_another() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    let first = finish_task_with_follow_up(&book, request(&task.id)).unwrap();
    let original_file_after_first = stored_file(&book, &task.id);

    // The response was lost; the client resends the same request.
    let retry = finish_task_with_follow_up(&book, request(&task.id)).unwrap();

    assert!(retry.reused_existing_follow_up);
    assert_eq!(retry.follow_up.id, first.follow_up.id);
    assert_eq!(notes_linking_back_to(&book, &task.id), 1);
    assert_eq!(
        stored_file(&book, &task.id),
        original_file_after_first,
        "an already finished original is not written again"
    );
}

#[test]
fn follow_up_retry_with_an_edited_title_finds_the_first_follow_up_by_its_ulid() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    let first = finish_task_with_follow_up(&book, request(&task.id)).unwrap();

    let mut retitled = request(&task.id);
    retitled.follow_up_title = "A different title".to_string();
    let retry = finish_task_with_follow_up(&book, retitled).unwrap();

    assert!(retry.reused_existing_follow_up);
    assert_eq!(
        retry.follow_up.id, first.follow_up.id,
        "kept as first saved"
    );
    assert_eq!(notes_linking_back_to(&book, &task.id), 1);
}

#[test]
fn finishing_a_cancelled_task_with_a_follow_up_moves_it_to_done() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    let mut cancelled = book
        .store
        .read_note(&NoteId::parse(&task.id).unwrap())
        .unwrap();
    cancelled.metadata.status = Some(NoteStatus::Cancelled);
    book.save_note(&cancelled).unwrap();

    let outcome = finish_task_with_follow_up(&book, request(&task.id)).unwrap();

    assert_eq!(outcome.original.metadata.status, Some(NoteStatus::Done));
    let stored_original = book
        .store
        .read_note(&NoteId::parse(&task.id).unwrap())
        .unwrap();
    assert_eq!(stored_original.metadata.status, Some(NoteStatus::Done));
    assert_eq!(stored_original.body, TASK_BODY);
}

#[test]
fn failed_follow_up_write_leaves_the_original_open_and_untouched() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    let original_file_before = stored_file(&book, &task.id);

    let error = finish_task_with_follow_up_saving_with(&book, request(&task.id), |_, _| {
        Err(CoreError::InvalidBook("disk full".to_string()))
    })
    .unwrap_err();

    assert!(error.to_string().contains("disk full"));
    assert_eq!(stored_file(&book, &task.id), original_file_before);
    assert_eq!(notes_linking_back_to(&book, &task.id), 0);
}

#[test]
fn failure_closing_the_original_keeps_the_follow_up_and_a_retry_finishes_without_a_second_one() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    let saves = Cell::new(0);
    let error = finish_task_with_follow_up_saving_with(&book, request(&task.id), |book, note| {
        saves.set(saves.get() + 1);
        if saves.get() == 2 {
            return Err(CoreError::InvalidBook("disk full".to_string()));
        }
        book.save_note(note)
    })
    .unwrap_err();
    assert!(error.to_string().contains("follow-up was saved"));
    let stored_original = book
        .store
        .read_note(&NoteId::parse(&task.id).unwrap())
        .unwrap();
    assert_eq!(stored_original.metadata.status, None, "still open");

    let retry = finish_task_with_follow_up(&book, request(&task.id)).unwrap();

    assert!(retry.reused_existing_follow_up);
    assert_eq!(retry.original.metadata.status, Some(NoteStatus::Done));
    assert_eq!(notes_linking_back_to(&book, &task.id), 1);
}

#[test]
fn follow_up_refuses_items_that_are_no_longer_unchecked_and_changes_nothing() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    let original_file_before = stored_file(&book, &task.id);
    for stale_item in ["Collect trial errors", "Dropped idea", "Reworded item"] {
        let mut stale = request(&task.id);
        stale.carried_items = vec![stale_item.to_string()];
        assert!(
            finish_task_with_follow_up(&book, stale).is_err(),
            "{stale_item}"
        );
    }
    let mut carried_twice = request(&task.id);
    carried_twice.carried_items = vec!["Draft paragraph".to_string(); 2];
    assert!(finish_task_with_follow_up(&book, carried_twice).is_err());

    assert_eq!(stored_file(&book, &task.id), original_file_before);
    assert_eq!(notes_linking_back_to(&book, &task.id), 0);
}

#[test]
fn follow_up_refuses_an_empty_follow_up_a_bad_ulid_and_a_ulid_owned_by_another_note() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    let mut empty = request(&task.id);
    empty.carried_items.clear();
    empty.new_items = vec![" ".to_string()];
    assert!(finish_task_with_follow_up(&book, empty).is_err());

    let mut bad_ulid = request(&task.id);
    bad_ulid.follow_up_ulid = "not-a-ulid".to_string();
    assert!(finish_task_with_follow_up(&book, bad_ulid).is_err());

    let unrelated = create_note(&book, ObjectType::Note, "Unrelated", None).unwrap();
    let mut taken_ulid = request(&task.id);
    taken_ulid.follow_up_ulid = NoteId::parse(&unrelated.id).unwrap().ulid().to_string();
    let error = finish_task_with_follow_up(&book, taken_ulid).unwrap_err();
    assert!(error.to_string().contains("not a follow-up of this task"));

    let mut multi_line = request(&task.id);
    multi_line.new_items = vec!["first\nsecond".to_string()];
    assert!(finish_task_with_follow_up(&book, multi_line).is_err());

    let stored_original = book
        .store
        .read_note(&NoteId::parse(&task.id).unwrap())
        .unwrap();
    assert_eq!(stored_original.metadata.status, None);
}

#[test]
fn follow_up_inherits_the_original_privacy_flags() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    let mut private_task = book
        .store
        .read_note(&NoteId::parse(&task.id).unwrap())
        .unwrap();
    private_task.metadata.lifecycle.exclude_from_search = true;
    private_task.metadata.lifecycle.exclude_from_publish = true;
    book.save_note(&private_task).unwrap();

    let outcome = finish_task_with_follow_up(&book, request(&task.id)).unwrap();

    let lifecycle = &outcome.follow_up.metadata.lifecycle;
    assert!(lifecycle.exclude_from_search);
    assert!(lifecycle.exclude_from_publish);
    assert!(!lifecycle.hidden);
}
