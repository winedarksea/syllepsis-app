//! Undoing a reopening through the real status command and store.

use chrono::NaiveDate;

use super::*;
use crate::app::commands::{create_note, set_note_workflow_status, update_note};
use crate::app::tasks::completion_log;
use crate::model::{ClassificationKind, Note, ObjectType, TaskHandoffRecord};
use crate::storage::layout;

const FINISHED_ON: &str = "2026-07-01";
const REOPENED_ON: &str = "2026-07-09";

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Undo").unwrap();
    (dir, book)
}

fn date(month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, month, day).unwrap()
}

fn stored(book: &Book, id: &str) -> Note {
    book.store.read_note(&NoteId::parse(id).unwrap()).unwrap()
}

fn file_bytes(book: &Book, id: &str) -> Vec<u8> {
    let path = book
        .root
        .join(layout::note_filename(&NoteId::parse(id).unwrap()));
    std::fs::read(path).unwrap()
}

/// A to-do finished as `status` on [`FINISHED_ON`].
fn finished_task(book: &Book, status: NoteStatus) -> String {
    let mut note = create_note(book, ObjectType::Note, "fix gate", None).unwrap();
    note.metadata.classification.kind = ClassificationKind::Todo;
    let id = update_note(book, note).unwrap().id;
    set_note_workflow_status(book, &id, Some(status), FINISHED_ON).unwrap();
    id
}

fn undo_request(id: &str, reopened_status: Option<NoteStatus>) -> UndoTaskReopeningRequest {
    UndoTaskReopeningRequest {
        note_id: id.to_string(),
        previous_status: NoteStatus::Done,
        previous_completed: Some(date(7, 1)),
        previous_started: None,
        reopened_status,
    }
}

fn history_kinds(book: &Book, id: &str) -> Vec<TaskHistoryEventKind> {
    stored(book, id)
        .metadata
        .task_history
        .iter()
        .map(|event| event.event)
        .collect()
}

#[test]
fn undo_restores_the_original_completion_date_and_drops_the_reopened_event() {
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Done);
    set_note_workflow_status(&book, &id, Some(NoteStatus::Open), REOPENED_ON).unwrap();

    let restored = undo_task_reopening(&book, undo_request(&id, Some(NoteStatus::Open))).unwrap();

    assert_eq!(restored.metadata.status, Some(NoteStatus::Done));
    let completed = stored(&book, &id).metadata.dates.completed.unwrap();
    assert_eq!(completed.date, Some(date(7, 1)));
    assert_eq!(history_kinds(&book, &id), [TaskHistoryEventKind::Done]);
    let log = completion_log(&book, REOPENED_ON, false).unwrap();
    assert_eq!(log.days.len(), 1);
    assert_eq!(log.days[0].date, date(7, 1));
}

#[test]
fn undo_of_a_reopening_into_in_progress_takes_back_the_start_date_it_stamped() {
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Cancelled);
    set_note_workflow_status(&book, &id, Some(NoteStatus::Active), REOPENED_ON).unwrap();
    assert!(stored(&book, &id).metadata.dates.started.is_some());

    let request = UndoTaskReopeningRequest {
        previous_status: NoteStatus::Cancelled,
        ..undo_request(&id, Some(NoteStatus::Active))
    };
    undo_task_reopening(&book, request).unwrap();

    let metadata = stored(&book, &id).metadata;
    assert_eq!(metadata.status, Some(NoteStatus::Cancelled));
    assert!(metadata.dates.started.is_none());
    assert_eq!(metadata.dates.completed.unwrap().date, Some(date(7, 1)));
}

#[test]
fn undo_is_refused_and_writes_nothing_once_the_task_changed_since() {
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Done);
    set_note_workflow_status(&book, &id, Some(NoteStatus::Open), REOPENED_ON).unwrap();
    set_note_workflow_status(&book, &id, Some(NoteStatus::Deferred), REOPENED_ON).unwrap();
    let file_before = file_bytes(&book, &id);

    let error = undo_task_reopening(&book, undo_request(&id, Some(NoteStatus::Open))).unwrap_err();

    assert!(matches!(error, CoreError::Conflict(_)), "{error}");
    assert_eq!(file_bytes(&book, &id), file_before);
}

#[test]
fn undo_is_refused_when_the_task_was_finished_again() {
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Done);
    set_note_workflow_status(&book, &id, Some(NoteStatus::Open), REOPENED_ON).unwrap();
    set_note_workflow_status(&book, &id, Some(NoteStatus::Done), REOPENED_ON).unwrap();

    let undone = undo_task_reopening(&book, undo_request(&id, Some(NoteStatus::Open)));

    assert!(matches!(undone, Err(CoreError::Conflict(_))));
    let completed = stored(&book, &id).metadata.dates.completed.unwrap();
    assert_eq!(completed.date, Some(date(7, 9)));
}

#[test]
fn undo_rejects_a_change_that_was_no_reopening() {
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Done);
    let not_finished_before = UndoTaskReopeningRequest {
        previous_status: NoteStatus::Open,
        ..undo_request(&id, Some(NoteStatus::Active))
    };
    assert!(matches!(
        undo_task_reopening(&book, not_finished_before),
        Err(CoreError::InvalidBook(_))
    ));
    let into_finished = undo_request(&id, Some(NoteStatus::Cancelled));
    assert!(matches!(
        undo_task_reopening(&book, into_finished),
        Err(CoreError::InvalidBook(_))
    ));
}

#[test]
fn undo_clears_the_reopened_mark_the_reopening_put_on_the_latest_handoff() {
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Done);
    let follow_up = create_note(&book, ObjectType::Note, "next", None).unwrap();
    let follow_up_id = NoteId::parse(&follow_up.id).unwrap();
    let mut note = stored(&book, &id);
    note.metadata.handoff.handed_off_to.push(TaskHandoffRecord {
        follow_up_id: follow_up_id.clone(),
        handed_off_on: date(7, 1),
        completed_count: 1,
        carried_count: 1,
        new_count: 0,
        left_behind_count: 0,
        reopened: false,
        extra: Default::default(),
    });
    note.metadata
        .task_history
        .push(TaskHistoryEvent::handed_off(follow_up_id, date(7, 1)));
    book.save_note(&note).unwrap();
    set_note_workflow_status(&book, &id, Some(NoteStatus::Open), REOPENED_ON).unwrap();
    assert!(stored(&book, &id).metadata.handoff.handed_off_to[0].reopened);

    undo_task_reopening(&book, undo_request(&id, Some(NoteStatus::Open))).unwrap();

    let metadata = stored(&book, &id).metadata;
    assert!(!metadata.handoff.handed_off_to[0].reopened);
    assert_eq!(
        history_kinds(&book, &id),
        [TaskHistoryEventKind::Done, TaskHistoryEventKind::HandedOff]
    );
}
