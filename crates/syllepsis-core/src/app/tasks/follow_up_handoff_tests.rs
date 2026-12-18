//! The handoff record: its counts on both notes, through retries, reopening, and the copies and
//! views that must not repeat it.

use std::cell::Cell;

use super::tests::{book, request, saved_task, stored_file, TODAY};
use super::*;
use crate::app::commands::{fork_note, set_note_workflow_status, update_note};
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::app::tasks::{completion_log, find_unfinished_follow_up, task_list};
use crate::model::{TaskHandoffRecord, TaskHistoryEventKind};

fn stored(book: &Book, id: &str) -> Note {
    book.store.read_note(&NoteId::parse(id).unwrap()).unwrap()
}

fn set_body(book: &Book, id: &str, body: &str) {
    let mut edit = NoteDto::from_note(&stored(book, id));
    edit.body = body.to_string();
    update_note(book, edit).unwrap();
}

/// (completed, carried, new, left behind)
fn counts(record: &TaskHandoffRecord) -> (u32, u32, u32, u32) {
    (
        record.completed_count,
        record.carried_count,
        record.new_count,
        record.left_behind_count,
    )
}

fn only_record(book: &Book, id: &str) -> TaskHandoffRecord {
    let records = stored(book, id).metadata.handoff.handed_off_to;
    assert_eq!(records.len(), 1, "{records:?}");
    records[0].clone()
}

/// Run `request` with the second write (closing the original) failing.
fn fail_closing_the_original(book: &Book, request: FinishTaskWithFollowUpRequest) {
    let saves = Cell::new(0);
    finish_task_with_follow_up_saving_with(book, request, |book, note| {
        saves.set(saves.get() + 1);
        if saves.get() == 2 {
            return Err(CoreError::InvalidBook("disk full".to_string()));
        }
        book.save_note(note)
    })
    .unwrap_err();
}

#[test]
fn both_notes_record_what_was_completed_carried_added_and_left_behind() {
    let (_dir, book) = book();
    let task = saved_task(&book);

    let outcome = finish_task_with_follow_up(&book, request(&task.id)).unwrap();

    // TASK_BODY: one done, two open (one carried), one cancelled; one new item.
    let record = only_record(&book, &task.id);
    assert_eq!(counts(&record), (1, 1, 1, 1));
    assert_eq!(record.follow_up_id.as_str(), outcome.follow_up.id);
    assert_eq!(record.handed_off_on.to_string(), TODAY);
    assert!(!record.reopened);
    let continues = stored(&book, &outcome.follow_up.id)
        .metadata
        .handoff
        .continues
        .unwrap();
    assert_eq!(continues.original_id.as_str(), task.id);
    assert_eq!((continues.copied_count, continues.new_count), (1, 1));

    let tasks = task_list(&book, TODAY).unwrap();
    let entry = |id: &str| tasks.iter().find(|entry| entry.id == id).unwrap();
    assert_eq!(entry(&task.id).handoff, Some(record));
    assert_eq!(entry(&outcome.follow_up.id).continues, Some(continues));
}

#[test]
fn one_of_two_identical_items_is_carried_and_the_other_counted_as_left_behind() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    set_body(
        &book,
        &task.id,
        "- [x] Call the lab\n- [ ] Call the lab\n- [ ] Call the lab\n- [ ] \n",
    );
    let mut carry_one = request(&task.id);
    carry_one.carried_items = vec!["Call the lab".to_string()];
    carry_one.new_items.clear();

    finish_task_with_follow_up(&book, carry_one).unwrap();

    assert_eq!(counts(&only_record(&book, &task.id)), (1, 1, 0, 1));
}

#[test]
fn a_task_with_nothing_open_can_be_followed_up_with_new_work_only() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    set_body(&book, &task.id, "- [x] Plot\n- [x] Draft\n");
    let mut only_new = request(&task.id);
    only_new.carried_items.clear();

    let outcome = finish_task_with_follow_up(&book, only_new).unwrap();

    assert!(outcome.follow_up.body.starts_with("- [ ] Ask for review\n"));
    assert_eq!(counts(&only_record(&book, &task.id)), (2, 0, 1, 0));
}

#[test]
fn retry_after_a_failed_close_writes_one_correct_record() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    fail_closing_the_original(&book, request(&task.id));
    assert!(stored(&book, &task.id).metadata.handoff.is_empty());
    // Meanwhile the user ticks the item that was not carried.
    let ticked = stored(&book, &task.id)
        .body
        .replace("- [ ] Plot", "- [x] Plot");
    set_body(&book, &task.id, &ticked);

    let retry = finish_task_with_follow_up(&book, request(&task.id)).unwrap();

    assert!(retry.reused_existing_follow_up);
    assert_eq!(counts(&only_record(&book, &task.id)), (2, 1, 1, 0));
    let file_after_retry = stored_file(&book, &task.id);
    finish_task_with_follow_up(&book, request(&task.id)).unwrap();
    assert_eq!(stored_file(&book, &task.id), file_after_retry);
}

#[test]
fn retry_naming_other_items_than_the_saved_follow_up_is_refused() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    fail_closing_the_original(&book, request(&task.id));
    let original_before = stored_file(&book, &task.id);
    let mut claims_more = request(&task.id);
    claims_more
        .carried_items
        .push("Plot error by elevation".to_string());

    assert!(matches!(
        finish_task_with_follow_up(&book, claims_more),
        Err(CoreError::Conflict(_))
    ));
    assert_eq!(stored_file(&book, &task.id), original_before);
}

#[test]
fn an_already_done_task_gets_its_record_and_keeps_its_completion_date() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    set_note_workflow_status(&book, &task.id, Some(NoteStatus::Done), "2026-07-01").unwrap();

    finish_task_with_follow_up(&book, request(&task.id)).unwrap();

    let metadata = stored(&book, &task.id).metadata;
    assert_eq!(metadata.handoff.handed_off_to.len(), 1);
    assert_eq!(
        metadata.dates.completed.unwrap().date.unwrap().to_string(),
        "2026-07-01"
    );
}

#[test]
fn reopening_marks_the_record_as_history_from_the_board_and_from_the_editor() {
    let (_dir, book) = book();
    let from_board = saved_task(&book);
    finish_task_with_follow_up(&book, request(&from_board.id)).unwrap();
    set_note_workflow_status(&book, &from_board.id, Some(NoteStatus::Active), TODAY).unwrap();
    assert!(only_record(&book, &from_board.id).reopened);
    // Finished again without a follow-up: the old counts still do not describe this finish.
    set_note_workflow_status(&book, &from_board.id, Some(NoteStatus::Done), TODAY).unwrap();
    assert!(only_record(&book, &from_board.id).reopened);

    let from_editor = saved_task(&book);
    let mut other_request = request(&from_editor.id);
    other_request.follow_up_ulid = "01jf0000000000000000000002".to_string();
    let outcome = finish_task_with_follow_up(&book, other_request).unwrap();
    let mut edit = outcome.original;
    edit.metadata.status = None;
    // A DTO from before the finish, or a crafted one, can neither drop nor rewrite the record.
    edit.metadata.handoff = Default::default();
    update_note(&book, edit).unwrap();
    let record = only_record(&book, &from_editor.id);
    assert!(record.reopened);
    assert_eq!(counts(&record), (1, 1, 1, 1));
}

#[test]
fn finishing_again_after_reopening_adds_a_second_record() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    finish_task_with_follow_up(&book, request(&task.id)).unwrap();
    set_note_workflow_status(&book, &task.id, None, TODAY).unwrap();
    let mut second = request(&task.id);
    second.follow_up_ulid = "01jf0000000000000000000002".to_string();
    second.carried_items.clear();

    let outcome = finish_task_with_follow_up(&book, second).unwrap();

    let records = outcome.original.metadata.handoff.handed_off_to;
    assert_eq!(records.len(), 2);
    assert!(records[0].reopened && !records[1].reopened);
    assert_eq!(counts(&records[1]), (1, 0, 1, 2));
}

#[test]
fn a_plain_finish_and_a_duplicate_have_no_record() {
    let (_dir, book) = book();
    let plain = saved_task(&book);
    set_note_workflow_status(&book, &plain.id, Some(NoteStatus::Done), TODAY).unwrap();
    assert!(stored(&book, &plain.id).metadata.handoff.is_empty());

    let task = saved_task(&book);
    let outcome = finish_task_with_follow_up(&book, request(&task.id)).unwrap();
    for id in [&task.id, &outcome.follow_up.id] {
        assert!(fork_note(&book, id).unwrap().metadata.handoff.is_empty());
    }
}

#[test]
fn a_pin_locked_task_shows_no_handoff_counts_and_keeps_its_record() {
    let (_dir, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let task = saved_task(&book);
    finish_task_with_follow_up(&book, request(&task.id)).unwrap();
    let locked = set_note_pin_locked(&book, &task.id, true, &key)
        .unwrap()
        .note;

    assert!(locked.metadata.handoff.is_empty());
    let tasks = task_list(&book, TODAY).unwrap();
    let entry = tasks.iter().find(|entry| entry.id == task.id).unwrap();
    assert_eq!(entry.handoff, None);

    let mut retitled = locked;
    retitled.title = "Renamed while locked".to_string();
    let saved = update_note(&book, retitled).unwrap();
    only_record(&book, &saved.id);
}

#[test]
fn an_interrupted_finish_is_found_without_the_first_request_and_linked_after_an_edit() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    assert_eq!(find_unfinished_follow_up(&book, &task.id).unwrap(), None);
    let first = request(&task.id);
    fail_closing_the_original(&book, first.clone());

    let found = find_unfinished_follow_up(&book, &task.id).unwrap().unwrap();
    assert_eq!(found.carried_items, first.carried_items);
    // The request's blank entry was never saved.
    assert_eq!(found.new_items, ["Ask for review"]);
    // Edited since: a retry of the first request would be refused for its items.
    set_body(
        &book,
        &found.follow_up_id,
        "- [ ] something else entirely\n",
    );

    let link = FinishTaskWithFollowUpRequest {
        follow_up_ulid: first.follow_up_ulid.clone(),
        carried_items: vec![],
        new_items: vec![],
        links_saved_follow_up_only: true,
        ..first.clone()
    };
    let outcome = finish_task_with_follow_up(&book, link.clone()).unwrap();

    assert!(outcome.reused_existing_follow_up);
    assert_eq!(outcome.follow_up.id, found.follow_up_id);
    assert_eq!(counts(&only_record(&book, &task.id)), (1, 1, 1, 1));
    assert_eq!(find_unfinished_follow_up(&book, &task.id).unwrap(), None);

    // Linking never creates: a follow-up that is gone is an error, not a new empty note.
    let gone = FinishTaskWithFollowUpRequest {
        follow_up_ulid: crate::id::next_ulid(),
        ..link
    };
    let notes_before = book.store.read_all_notes().unwrap().len();
    assert!(finish_task_with_follow_up(&book, gone).is_err());
    assert_eq!(book.store.read_all_notes().unwrap().len(), notes_before);
}

#[test]
fn a_trashed_unfinished_follow_up_is_not_offered_again() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    fail_closing_the_original(&book, request(&task.id));
    let found = find_unfinished_follow_up(&book, &task.id).unwrap().unwrap();
    crate::app::lifecycle::request_deletion(&book, &found.follow_up_id).unwrap();
    assert_eq!(find_unfinished_follow_up(&book, &task.id).unwrap(), None);
}

#[test]
fn history_keeps_the_finish_the_handoff_and_the_reopening_apart_and_survives_an_editor_save() {
    let (_dir, book) = book();
    let task = saved_task(&book);
    fail_closing_the_original(&book, request(&task.id));
    let outcome = finish_task_with_follow_up(&book, request(&task.id)).unwrap();
    set_note_workflow_status(&book, &task.id, Some(NoteStatus::Open), TODAY).unwrap();
    set_body(&book, &task.id, "- [ ] typed after reopening\n");

    let log = completion_log(&book, TODAY, false).unwrap();
    assert!(log.days.is_empty(), "reopened work is not complete now");
    assert_eq!(log.history.len(), 1);
    assert_eq!(log.history[0].date.to_string(), TODAY);
    let events: Vec<_> = log.history[0]
        .events
        .iter()
        .map(|event| (event.event, event.follow_up_id.as_deref()))
        .collect();
    assert_eq!(
        events,
        [
            (TaskHistoryEventKind::Done, None),
            (
                TaskHistoryEventKind::HandedOff,
                Some(outcome.follow_up.id.as_str())
            ),
            (TaskHistoryEventKind::Reopened, None),
        ]
    );
    // The copy was never finished itself, and the API does not send the list with a note.
    let copy = fork_note(&book, &task.id).unwrap();
    assert!(stored(&book, &copy.id).metadata.task_history.is_empty());
    assert!(NoteDto::from_note(&stored(&book, &task.id))
        .metadata
        .task_history
        .is_empty());
}
