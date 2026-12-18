//! Undo of a reopening: puts a task just reopened from Done or Cancelled back as it was.
//!
//! Reopening clears `dates.completed` and keeps no copy (see [`super::status_dates`]), so the
//! client, which listed the task before the change, sends back the dates it held. Setting Done
//! again instead would stamp today as the completion day and log a second finish.
//!
//! The reopened task is taken back, not finished again: the Reopened event the reopening added is
//! dropped, so the history reads as if the slip never happened (a fresh Done event would date the
//! finish to today; keeping Reopened would leave a finished task the history calls open).
//!
//! Like `set_note_workflow_status` this writes metadata only, so a PIN-locked note's sealed body
//! is saved back untouched, and it goes through the same plain save.

use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use super::status_dates::{absolute_flex_date, is_finished_task_status};
use crate::app::NoteDto;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::{Metadata, NoteStatus, TaskHistoryEvent, TaskHistoryEventKind};
use crate::storage::{Book, NoteStore};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct UndoTaskReopeningRequest {
    pub note_id: String,
    /// Done or Cancelled: the status the reopening left.
    pub previous_status: NoteStatus,
    /// The task's absolute completion date before the reopening (`None` when it had none).
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub previous_completed: Option<NaiveDate>,
    /// Its absolute start date before the reopening, which stamps one when it enters In progress.
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub previous_started: Option<NaiveDate>,
    /// The status the reopening set (`None` for no status). Any other status now means the task
    /// changed since, and the undo is refused rather than overwrite that change.
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub reopened_status: Option<NoteStatus>,
}

/// Restore the task to `previous_status` with its own dates. Refused with
/// [`CoreError::Conflict`] when the note no longer looks just reopened: another status, a
/// completion date, or a last history event other than Reopened.
pub fn undo_task_reopening(book: &Book, request: UndoTaskReopeningRequest) -> CoreResult<NoteDto> {
    if !is_finished_task_status(Some(request.previous_status))
        || is_finished_task_status(request.reopened_status)
    {
        return Err(CoreError::InvalidBook(
            "only a change from Done or Cancelled to an open status is a reopening to undo"
                .to_string(),
        ));
    }
    let mut note = book.store.read_note(&NoteId::parse(&request.note_id)?)?;
    refuse_unless_still_just_reopened(&note.metadata, &note.title, &request)?;

    let metadata = &mut note.metadata;
    metadata.status = Some(request.previous_status);
    metadata.dates.completed = request.previous_completed.map(absolute_flex_date);
    // Only a start date the reopening stamped is taken back; an unchanged one keeps any relative
    // part the absolute date alone would lose.
    let current_started = metadata.dates.started.as_ref().and_then(|date| date.date);
    if current_started != request.previous_started {
        metadata.dates.started = request.previous_started.map(absolute_flex_date);
    }
    metadata.task_history.pop();
    restore_latest_handoff_reopened_flag(metadata);
    metadata.dates.updated = Utc::now();
    book.save_note(&note)?;
    Ok(NoteDto::from_note(&note))
}

fn refuse_unless_still_just_reopened(
    metadata: &Metadata,
    title: &str,
    request: &UndoTaskReopeningRequest,
) -> CoreResult<()> {
    let last_event_is_reopening = metadata
        .task_history
        .last()
        .is_some_and(|event| event.event == TaskHistoryEventKind::Reopened);
    if metadata.status == request.reopened_status
        && metadata.dates.completed.is_none()
        && last_event_is_reopening
    {
        return Ok(());
    }
    Err(CoreError::Conflict(format!(
        "'{title}' changed after it was reopened, so the reopening was not undone"
    )))
}

/// Reopening marks the latest handoff as reopened after (its counts became history). With the
/// Reopened event dropped, the mark stays only if another reopening still follows that handoff.
/// A handoff the history does not record (made before events were kept) keeps its mark: whether
/// an earlier reopening set it is unknown, and the mark is the cautious reading.
fn restore_latest_handoff_reopened_flag(metadata: &mut Metadata) {
    let history = &metadata.task_history;
    let Some(latest_handoff) = metadata.handoff.handed_off_to.last_mut() else {
        return;
    };
    if let Some(handoff_event_index) = history
        .iter()
        .rposition(|event| is_handoff_to(event, &latest_handoff.follow_up_id))
    {
        latest_handoff.reopened = history[handoff_event_index + 1..]
            .iter()
            .any(|event| event.event == TaskHistoryEventKind::Reopened);
    }
}

fn is_handoff_to(event: &TaskHistoryEvent, follow_up_id: &NoteId) -> bool {
    event.event == TaskHistoryEventKind::HandedOff
        && event
            .follow_up_id
            .as_ref()
            .is_some_and(|id| id.same_identity(follow_up_id))
}

#[cfg(test)]
#[path = "reopening_undo_tests.rs"]
mod tests;
