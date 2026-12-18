//! Undo of a reopening: puts a task just reopened from Done or Cancelled back exactly as it was.
//!
//! Reopening clears `dates.completed` and keeps no copy in the note (see [`super::status_dates`]).
//! So the quick status command ([`set_note_workflow_status_reporting_reopening`]) captures the
//! task's status fields before and after the one reopening it saved, as a [`TaskReopening`];
//! the caller keeps it (the app in memory, [`TaskReopeningUndos`]) and the client holds only a
//! token. Nothing the client sends decides what is restored, so a stale list cannot invent a
//! reopening or a completion date.
//!
//! [`undo_task_reopening`] restores the "before" fields only while the note still holds exactly
//! the "after" ones; any later change to them (a new finish or reopening, a date set in the
//! editor) refuses with [`CoreError::Conflict`] rather than overwrite it. Restoring the earlier
//! history drops the Reopened event, so the history reads as if the slip never happened (a fresh
//! Done event would date the finish to today). The body and every other field are left alone.
//!
//! Like `set_note_workflow_status` this writes metadata only, so a PIN-locked note's sealed body
//! is saved back untouched, through the same plain save.

use std::collections::VecDeque;
use std::path::PathBuf;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::parse_client_local_date;
use super::status_dates::{apply_workflow_status_change, is_finished_task_status};
use crate::app::NoteDto;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::{FlexDate, Metadata, NoteStatus, TaskHandoff, TaskHistoryEvent};
use crate::storage::{Book, NoteStore};

/// How many reopenings stay undoable at once. A toast offers Undo for seconds, so only the
/// latest few can still be asked for; older ones are forgotten (their Undo reports so).
pub const TASK_REOPENING_UNDOS_KEPT: usize = 32;

/// Every field a workflow status change can move, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TaskStatusFields {
    status: Option<NoteStatus>,
    completed: Option<FlexDate>,
    started: Option<FlexDate>,
    task_history: Vec<TaskHistoryEvent>,
    handoff: TaskHandoff,
}

impl TaskStatusFields {
    fn of(metadata: &Metadata) -> Self {
        TaskStatusFields {
            status: metadata.status,
            completed: metadata.dates.completed.clone(),
            started: metadata.dates.started.clone(),
            task_history: metadata.task_history.clone(),
            handoff: metadata.handoff.clone(),
        }
    }

    fn restore_into(self, metadata: &mut Metadata) {
        metadata.status = self.status;
        metadata.dates.completed = self.completed;
        metadata.dates.started = self.started;
        metadata.task_history = self.task_history;
        metadata.handoff = self.handoff;
    }
}

/// One saved reopening: the task's status fields just before it and as the save stored them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskReopening {
    book_root: PathBuf,
    note_id: NoteId,
    before: TaskStatusFields,
    after: TaskStatusFields,
}

impl TaskReopening {
    pub fn note_id(&self) -> &NoteId {
        &self.note_id
    }
}

/// What the quick status command saved, and the reopening it made, if it made one.
#[derive(Debug, Clone)]
pub struct WorkflowStatusChange {
    pub note: NoteDto,
    pub reopening: Option<TaskReopening>,
}

/// The status command's answer to the client: the saved note and, when the change reopened a
/// finished task, the token its Undo sends back (see [`TaskReopeningUndos`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct WorkflowStatusChangeOutcome {
    pub note: NoteDto,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub reopening_undo_token: Option<String>,
}

/// `set_note_workflow_status`, also reporting a reopening (Done or Cancelled to any open status
/// or none) judged from the stored note, never from what a client list showed.
pub fn set_note_workflow_status_reporting_reopening(
    book: &Book,
    id: &str,
    status: Option<NoteStatus>,
    today_date: &str,
) -> CoreResult<WorkflowStatusChange> {
    let today = parse_client_local_date(today_date)?;
    let note_id = NoteId::parse(id)?;
    let mut note = book.store.read_note(&note_id)?;
    let before = TaskStatusFields::of(&note.metadata);
    apply_workflow_status_change(&mut note.metadata, status, today);
    note.metadata.dates.updated = Utc::now();
    book.save_note(&note)?;
    let reopened = is_finished_task_status(before.status) && !is_finished_task_status(status);
    let reopening = reopened.then(|| TaskReopening {
        book_root: book.root.clone(),
        note_id: note.id.clone(),
        before,
        after: TaskStatusFields::of(&note.metadata),
    });
    Ok(WorkflowStatusChange {
        note: NoteDto::from_note(&note),
        reopening,
    })
}

/// Starts the `Conflict` message of an Undo that cannot run at all: its reopening is unknown
/// (already used, forgotten, from before a restart) or in another book. The client matches it.
pub const REOPENING_UNDO_UNAVAILABLE_MARKER: &str = "reopening undo unavailable:";
/// Starts the `Conflict` message of an Undo refused because the task changed after the
/// reopening. The client matches it.
pub const REOPENED_TASK_CHANGED_MARKER: &str = "reopened task changed:";

fn undo_unavailable() -> CoreError {
    CoreError::Conflict(format!(
        "{REOPENING_UNDO_UNAVAILABLE_MARKER} this reopening can no longer be undone, so the task \
         was left as it is"
    ))
}

/// Put the task back as it was before `reopening`, if nothing has moved its status fields since.
pub fn undo_task_reopening(book: &Book, reopening: &TaskReopening) -> CoreResult<NoteDto> {
    if book.root != reopening.book_root {
        return Err(undo_unavailable());
    }
    let mut note = book.store.read_note(&reopening.note_id)?;
    if TaskStatusFields::of(&note.metadata) != reopening.after {
        return Err(CoreError::Conflict(format!(
            "{REOPENED_TASK_CHANGED_MARKER} '{}' changed after it was reopened, so it was left as \
             it is",
            note.title
        )));
    }
    reopening.before.clone().restore_into(&mut note.metadata);
    note.metadata.dates.updated = Utc::now();
    book.save_note(&note)?;
    Ok(NoteDto::from_note(&note))
}

/// [`undo_task_reopening`] for the reopening `undos` keeps under `token` (for `note_id`). The
/// token is used up only by a restore or a refusal, which no retry could change; after any other
/// error (a failed read or save) it stays, so the toast's Undo can be pressed again.
pub fn undo_remembered_task_reopening(
    book: &Book,
    undos: &mut TaskReopeningUndos,
    token: &str,
    note_id: &str,
) -> CoreResult<NoteDto> {
    let reopening = undos
        .find(token, note_id)
        .ok_or_else(undo_unavailable)?
        .clone();
    let outcome = undo_task_reopening(book, &reopening);
    if matches!(outcome, Ok(_) | Err(CoreError::Conflict(_))) {
        undos.forget(token);
    }
    outcome
}

/// The reopenings still undoable, by token, newest last. Held by the app for the session only.
#[derive(Debug, Default)]
pub struct TaskReopeningUndos {
    entries: VecDeque<(String, TaskReopening)>,
}

impl TaskReopeningUndos {
    /// Keep `reopening` and return the token its Undo sends back.
    pub fn remember(&mut self, reopening: TaskReopening) -> String {
        let token = ulid::Ulid::new().to_string();
        self.entries.push_back((token.clone(), reopening));
        while self.entries.len() > TASK_REOPENING_UNDOS_KEPT {
            self.entries.pop_front();
        }
        token
    }

    /// The reopening behind `token`, if it is still kept and is for `note_id`.
    fn find(&self, token: &str, note_id: &str) -> Option<&TaskReopening> {
        self.entries
            .iter()
            .find(|(kept_token, reopening)| {
                kept_token == token && reopening.note_id.as_str() == note_id
            })
            .map(|(_, reopening)| reopening)
    }

    fn forget(&mut self, token: &str) {
        self.entries.retain(|(kept_token, _)| kept_token != token);
    }
}

#[cfg(test)]
#[path = "reopening_undo_tests.rs"]
mod tests;
