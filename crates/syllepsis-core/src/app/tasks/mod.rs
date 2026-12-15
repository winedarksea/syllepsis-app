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
pub mod status_dates;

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
pub use status_dates::{
    apply_workflow_status_change, is_finished_task_status, parse_client_local_date,
    record_reopening_of_finished_task,
};

use std::cmp::Reverse;

use serde::{Deserialize, Serialize};

use crate::app::search::category_privacy_flags;
use crate::error::CoreResult;
use crate::model::NoteVisibility;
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
    fn includes(self, note: &crate::model::Note) -> bool {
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
    let category_privacy = category_privacy_flags(book)?;
    let mut tasks: Vec<TaskEntry> = book
        .store
        .read_all_notes()?
        .iter()
        .filter(|note| scope.includes(note))
        .filter(|note| category_privacy.note_matches_visibility(note, NoteVisibility::Active))
        .map(|note| TaskEntry::from_note(note, today, todo_archive_days))
        .collect();
    tasks.sort_by_key(|task| Reverse(task.updated));
    Ok(tasks)
}

/// The visible finished tasks grouped for the completion log (see [`CompletionLog`]).
pub fn completion_log(book: &Book, today_date: &str) -> CoreResult<CompletionLog> {
    Ok(build_completion_log(task_list(book, today_date)?))
}

#[cfg(test)]
mod tests;
