//! Undoing a reopening through the real status command and store.

use chrono::NaiveDate;

use super::*;
use crate::app::commands::{create_note, set_note_workflow_status, update_note};
use crate::app::tasks::completion_log;
use crate::model::{ClassificationKind, Note, ObjectType, TaskHandoffRecord, TaskHistoryEventKind};
use crate::storage::layout;

const FINISHED_ON: &str = "2026-07-01";
const REOPENED_ON: &str = "2026-07-09";
const FINISHED_AGAIN_ON: &str = "2026-07-10";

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

/// Change the status through the quick command and return the reopening it reported.
fn change(book: &Book, id: &str, status: Option<NoteStatus>, on: &str) -> Option<TaskReopening> {
    set_note_workflow_status_reporting_reopening(book, id, status, on)
        .unwrap()
        .reopening
}

fn reopen(book: &Book, id: &str, status: NoteStatus) -> TaskReopening {
    change(book, id, Some(status), REOPENED_ON).expect("a reopening")
}

fn history_kinds(book: &Book, id: &str) -> Vec<TaskHistoryEventKind> {
    stored(book, id)
        .metadata
        .task_history
        .iter()
        .map(|event| event.event)
        .collect()
}

fn completed_on(book: &Book, id: &str) -> Option<NaiveDate> {
    stored(book, id)
        .metadata
        .dates
        .completed
        .and_then(|date| date.date)
}

#[test]
fn undo_restores_the_original_completion_date_and_drops_the_reopened_event() {
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Done);
    let reopening = reopen(&book, &id, NoteStatus::Open);

    let restored = undo_task_reopening(&book, &reopening).unwrap();

    assert_eq!(restored.metadata.status, Some(NoteStatus::Done));
    assert_eq!(completed_on(&book, &id), Some(date(7, 1)));
    assert_eq!(history_kinds(&book, &id), [TaskHistoryEventKind::Done]);
    let log = completion_log(&book, REOPENED_ON, false).unwrap();
    assert_eq!(log.days[0].date, date(7, 1));
}

#[test]
fn undo_of_a_reopening_into_in_progress_takes_back_the_start_date_it_stamped() {
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Cancelled);
    let reopening = reopen(&book, &id, NoteStatus::Active);
    assert!(stored(&book, &id).metadata.dates.started.is_some());

    undo_task_reopening(&book, &reopening).unwrap();

    let metadata = stored(&book, &id).metadata;
    assert_eq!(metadata.status, Some(NoteStatus::Cancelled));
    assert!(metadata.dates.started.is_none());
    assert_eq!(completed_on(&book, &id), Some(date(7, 1)));
}

/// Review scenario 1: an Undo kept from the first of two reopenings must not replace the finish
/// in between.
#[test]
fn an_undo_from_an_earlier_reopening_is_refused_after_a_later_finish_and_reopening() {
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Done);
    let first = reopen(&book, &id, NoteStatus::Open);
    set_note_workflow_status(&book, &id, Some(NoteStatus::Done), FINISHED_AGAIN_ON).unwrap();
    let second = change(&book, &id, Some(NoteStatus::Open), FINISHED_AGAIN_ON).unwrap();
    let file_before = file_bytes(&book, &id);

    let stale = undo_task_reopening(&book, &first).unwrap_err();

    assert!(matches!(stale, CoreError::Conflict(_)), "{stale}");
    assert_eq!(file_bytes(&book, &id), file_before);
    undo_task_reopening(&book, &second).unwrap();
    assert_eq!(completed_on(&book, &id), Some(date(7, 10)));
    assert_eq!(
        history_kinds(&book, &id),
        [
            TaskHistoryEventKind::Done,
            TaskHistoryEventKind::Reopened,
            TaskHistoryEventKind::Done
        ]
    );
}

/// Review scenario 2: a start date set after the reopening is the user's, not the reopening's.
#[test]
fn undo_is_refused_once_a_start_date_was_set_after_the_reopening() {
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Done);
    let reopening = reopen(&book, &id, NoteStatus::Active);
    let mut edited = NoteDto::from_note(&stored(&book, &id));
    edited.metadata.dates.started = Some(FlexDate {
        date: Some(date(7, 5)),
        ..Default::default()
    });
    update_note(&book, edited).unwrap();

    let refused = undo_task_reopening(&book, &reopening).unwrap_err();

    assert!(matches!(refused, CoreError::Conflict(_)), "{refused}");
    let started = stored(&book, &id).metadata.dates.started.unwrap();
    assert_eq!(started.date, Some(date(7, 5)));
    assert_eq!(stored(&book, &id).metadata.status, Some(NoteStatus::Active));
}

/// Review scenario 3: the editor already reopened the task; a list that still shows it as Done
/// asks for Open, which changes nothing, so no reopening is reported to undo.
#[test]
fn no_reopening_is_reported_when_the_stored_task_was_already_open() {
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Done);
    let mut reopened_in_editor = NoteDto::from_note(&stored(&book, &id));
    reopened_in_editor.metadata.status = Some(NoteStatus::Open);
    reopened_in_editor.metadata.dates.completed = None;
    update_note(&book, reopened_in_editor).unwrap();

    assert!(change(&book, &id, Some(NoteStatus::Open), REOPENED_ON).is_none());
    assert!(change(&book, &id, Some(NoteStatus::Active), REOPENED_ON).is_none());
    assert!(change(&book, &id, Some(NoteStatus::Done), REOPENED_ON).is_none());
    assert!(change(&book, &id, Some(NoteStatus::Cancelled), REOPENED_ON).is_none());
}

#[test]
fn undo_restores_the_latest_handoff_exactly_as_it_was() {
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
    let handoff_before = stored(&book, &id).metadata.handoff;
    let reopening = reopen(&book, &id, NoteStatus::Open);
    assert!(stored(&book, &id).metadata.handoff.handed_off_to[0].reopened);

    undo_task_reopening(&book, &reopening).unwrap();

    assert_eq!(stored(&book, &id).metadata.handoff, handoff_before);
}

fn conflict_message(outcome: CoreResult<NoteDto>) -> String {
    match outcome {
        Err(CoreError::Conflict(message)) => message,
        other => panic!("expected a conflict, got {other:?}"),
    }
}

#[test]
fn the_undo_list_gives_each_reopening_once_and_only_for_its_note() {
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Done);
    let mut undos = TaskReopeningUndos::default();
    let token = undos.remember(reopen(&book, &id, NoteStatus::Open));
    let other_note = "note-other-01J0000000000000000000000";

    let wrong_note = undo_remembered_task_reopening(&book, &mut undos, &token, other_note);
    assert!(conflict_message(wrong_note).starts_with(REOPENING_UNDO_UNAVAILABLE_MARKER));
    assert!(undo_remembered_task_reopening(&book, &mut undos, &token, &id).is_ok());
    let used = undo_remembered_task_reopening(&book, &mut undos, &token, &id);
    assert!(conflict_message(used).starts_with(REOPENING_UNDO_UNAVAILABLE_MARKER));
}

#[test]
fn a_refusal_for_a_changed_task_is_told_apart_and_uses_the_token_up() {
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Done);
    let mut undos = TaskReopeningUndos::default();
    let token = undos.remember(reopen(&book, &id, NoteStatus::Open));
    set_note_workflow_status(&book, &id, Some(NoteStatus::Deferred), REOPENED_ON).unwrap();

    let changed = undo_remembered_task_reopening(&book, &mut undos, &token, &id);
    assert!(conflict_message(changed).starts_with(REOPENED_TASK_CHANGED_MARKER));
    let again = undo_remembered_task_reopening(&book, &mut undos, &token, &id);
    assert!(conflict_message(again).starts_with(REOPENING_UNDO_UNAVAILABLE_MARKER));
}

#[test]
fn an_undo_from_another_book_is_unavailable() {
    let (_dir, book) = book();
    let (_other_dir, other_book) = self::book();
    let id = finished_task(&book, NoteStatus::Done);
    let reopening = reopen(&book, &id, NoteStatus::Open);
    let refused = undo_task_reopening(&other_book, &reopening);
    assert!(conflict_message(refused).starts_with(REOPENING_UNDO_UNAVAILABLE_MARKER));
}

/// A failed save is no answer to the Undo: its token stays for another press.
#[cfg(unix)]
#[test]
fn a_failed_save_keeps_the_token_for_another_try() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Done);
    let mut undos = TaskReopeningUndos::default();
    let token = undos.remember(reopen(&book, &id, NoteStatus::Open));
    let note_folder = book
        .root
        .join(layout::note_filename(&NoteId::parse(&id).unwrap()))
        .parent()
        .unwrap()
        .to_path_buf();
    let writable = std::fs::metadata(&note_folder).unwrap().permissions();
    std::fs::set_permissions(&note_folder, std::fs::Permissions::from_mode(0o555)).unwrap();

    let failed = undo_remembered_task_reopening(&book, &mut undos, &token, &id);

    std::fs::set_permissions(&note_folder, writable).unwrap();
    assert!(
        matches!(failed, Err(ref error) if !matches!(error, CoreError::Conflict(_))),
        "{failed:?}"
    );
    assert_eq!(stored(&book, &id).metadata.status, Some(NoteStatus::Open));
    undo_remembered_task_reopening(&book, &mut undos, &token, &id).unwrap();
    assert_eq!(completed_on(&book, &id), Some(date(7, 1)));
}

#[test]
fn the_undo_list_forgets_the_oldest_beyond_its_capacity() {
    let (_dir, book) = book();
    let id = finished_task(&book, NoteStatus::Done);
    let reopening = reopen(&book, &id, NoteStatus::Open);
    let mut undos = TaskReopeningUndos::default();
    let oldest = undos.remember(reopening.clone());
    for _ in 0..TASK_REOPENING_UNDOS_KEPT {
        undos.remember(reopening.clone());
    }
    let forgotten = undo_remembered_task_reopening(&book, &mut undos, &oldest, &id);
    assert!(conflict_message(forgotten).starts_with(REOPENING_UNDO_UNAVAILABLE_MARKER));
}
