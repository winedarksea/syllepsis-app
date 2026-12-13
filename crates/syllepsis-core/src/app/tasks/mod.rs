//! Tasks: notes classified as to-dos or carrying a workflow status, listed without bodies for the
//! Tasks view (List and Board), plus the completion log and the status-to-dates rules.
//!
//! Everything here is read-only except [`status_dates`], which the write paths call. In
//! particular `aged_out` never moves, archives or rewrites a note.

pub mod completion_log;
pub mod entry;
pub mod status_dates;

pub use completion_log::{build_completion_log, CompletionLog, CompletionLogDay};
pub use entry::{finished_task_is_aged_out, note_is_task, TaskEntry};
pub use status_dates::{
    apply_workflow_status_change, clear_completed_date_when_reopened, is_finished_task_status,
    parse_client_local_date,
};

use std::cmp::Reverse;

use crate::app::search::category_privacy_flags;
use crate::error::CoreResult;
use crate::model::NoteVisibility;
use crate::storage::{Book, NoteStore};

/// Every visible task in the book, most recently updated first. Hidden, archived, trashed and
/// category-hidden notes are left out, as in the other default listings. `today_date` is the
/// client's local `YYYY-MM-DD`, which `aged_out` is measured against.
pub fn task_list(book: &Book, today_date: &str) -> CoreResult<Vec<TaskEntry>> {
    let today = parse_client_local_date(today_date)?;
    let todo_archive_days = book.config.cleanup.todo_archive_days;
    let category_privacy = category_privacy_flags(book)?;
    let mut tasks: Vec<TaskEntry> = book
        .store
        .read_all_notes()?
        .iter()
        .filter(|note| note_is_task(note))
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
