//! Tasks: notes classified as to-dos or carrying a workflow status, listed without bodies for the
//! Tasks view (List and Board), plus the completion log and the status-to-dates rules.
//!
//! Everything here is read-only except [`status_dates`], which the write paths call,
//! [`follow_up`], which finishes a task into a new linked to-do, and [`checklist_ticking`], which
//! ticks one item. In particular `aged_out` never moves, archives or rewrites a note.

pub mod checklist_ticking;
pub mod completion_log;
pub mod entry;
pub mod follow_up;
mod handoff_record;
pub mod history;
pub mod reopening_undo;
pub mod status_dates;
pub mod unfinished_follow_up;

pub use checklist_ticking::{
    note_checklist, set_checklist_item_checked, NoteChecklist, NoteChecklistItem,
    SavedChecklistItem, SetChecklistItemOutcome,
};
pub use completion_log::{build_completion_log, CompletionLog, CompletionLogDay};
pub use entry::{finished_task_is_aged_out, note_is_task, TaskEntry};
pub use follow_up::{
    finish_task_with_follow_up, follow_up_body, FinishTaskWithFollowUpOutcome,
    FinishTaskWithFollowUpRequest,
};
pub use history::{build_task_history, known_task_events, TaskHistoryDay, TaskHistoryEntry};
pub use reopening_undo::{
    set_note_workflow_status_reporting_reopening, undo_remembered_task_reopening,
    undo_task_reopening, TaskReopening, TaskReopeningUndos, WorkflowStatusChange,
    WorkflowStatusChangeOutcome, REOPENED_TASK_CHANGED_MARKER, REOPENING_UNDO_UNAVAILABLE_MARKER,
};
pub use status_dates::{
    apply_workflow_status_change, is_finished_task_status, parse_client_local_date,
    record_task_finish_or_reopening,
};
pub use unfinished_follow_up::{find_unfinished_follow_up, UnfinishedFollowUp};

use std::cmp::Reverse;

use serde::{Deserialize, Serialize};

use crate::app::search::category_privacy_flags;
use crate::error::CoreResult;
use crate::model::{Note, NoteVisibility};
use crate::storage::{Book, NoteStore};

/// Which notes the Tasks view lists. `Tasks` (the default) is to-dos plus notes with a workflow
/// status, so a fresh to-do shows without one. `AllNotes` adds every other visible note, for
/// users who run the board over the whole book (they sit in To-Do with no status).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum TaskListScope {
    #[default]
    Tasks,
    AllNotes,
}

impl TaskListScope {
    fn includes(self, note: &Note) -> bool {
        self == TaskListScope::AllNotes || note_is_task(note)
    }
}

/// Every visible task in the book, most recently updated first. Hidden, archived, trashed and
/// category-hidden notes are left out, as in the other default listings. `today_date` is the
/// client's local `YYYY-MM-DD`, which `aged_out` is measured against.
pub fn task_list(book: &Book, today_date: &str) -> CoreResult<Vec<TaskEntry>> {
    task_list_in_scope(book, today_date, TaskListScope::Tasks)
}

/// [`task_list`] over the notes `scope` names; the visibility rules are the same.
pub fn task_list_in_scope(
    book: &Book,
    today_date: &str,
    scope: TaskListScope,
) -> CoreResult<Vec<TaskEntry>> {
    let today = parse_client_local_date(today_date)?;
    let todo_archive_days = book.config.cleanup.todo_archive_days;
    let mut tasks: Vec<TaskEntry> =
        visible_notes(book, DEFAULT_VIEW_VISIBILITIES, |note| scope.includes(note))?
            .iter()
            .map(|note| TaskEntry::from_note(note, today, todo_archive_days))
            .collect();
    tasks.sort_by_key(|task| Reverse(task.updated));
    Ok(tasks)
}

/// The visible finished tasks by day, and the history of every visible task (see
/// [`CompletionLog`]). A note whose status was removed is no task now but still has its history.
///
/// `include_archived` adds archived tasks (marked [`TaskEntry::archived`]): archiving is how
/// finished work is usually cleared away, so without it the log loses the very records it is for.
/// Only `NoteVisibility::Archived` is added, so hidden, category-hidden and trashed notes stay out
/// exactly as in the Notebox's Archived listing.
pub fn completion_log(
    book: &Book,
    today_date: &str,
    include_archived: bool,
) -> CoreResult<CompletionLog> {
    let today = parse_client_local_date(today_date)?;
    let todo_archive_days = book.config.cleanup.todo_archive_days;
    let visibilities = if include_archived {
        DEFAULT_AND_ARCHIVED_VISIBILITIES
    } else {
        DEFAULT_VIEW_VISIBILITIES
    };
    let notes = visible_notes(book, visibilities, |note| {
        note_is_task(note) || !note.metadata.task_history.is_empty()
    })?;
    let finished_tasks = notes
        .iter()
        .filter(|note| is_finished_task_status(note.metadata.status))
        .map(|note| TaskEntry::from_note(note, today, todo_archive_days))
        .collect();
    Ok(CompletionLog {
        history: build_task_history(&notes),
        ..build_completion_log(finished_tasks)
    })
}

const DEFAULT_VIEW_VISIBILITIES: &[NoteVisibility] = &[NoteVisibility::Active];
const DEFAULT_AND_ARCHIVED_VISIBILITIES: &[NoteVisibility] =
    &[NoteVisibility::Active, NoteVisibility::Archived];

/// The `wanted` notes in any of `visibilities` (category privacy applied).
fn visible_notes(
    book: &Book,
    visibilities: &[NoteVisibility],
    wanted: impl Fn(&Note) -> bool,
) -> CoreResult<Vec<Note>> {
    let category_privacy = category_privacy_flags(book)?;
    let mut notes = book.store.read_all_notes()?;
    notes.retain(|note| {
        wanted(note)
            && visibilities
                .iter()
                .any(|&visibility| category_privacy.note_matches_visibility(note, visibility))
    });
    Ok(notes)
}

#[cfg(test)]
mod tests;
