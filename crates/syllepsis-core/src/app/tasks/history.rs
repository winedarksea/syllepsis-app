//! The task history: every finish, cancellation, handoff and reopening of the visible tasks by day.
//! Unlike the completion log it keeps tasks that were reopened since.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::entry::task_display_title;
use crate::model::{Metadata, Note, NoteStatus, TaskHistoryEvent, TaskHistoryEventKind};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TaskHistoryEntry {
    pub note_id: String,
    /// As in [`super::TaskEntry::title`].
    pub title: String,
    pub event: TaskHistoryEventKind,
    /// Where the work went, for a handoff.
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub follow_up_id: Option<String>,
    /// As in [`super::TaskEntry::archived`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub archived: bool,
}

/// One day's events: by task title, and in the order they happened within a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TaskHistoryDay {
    pub date: NaiveDate,
    pub events: Vec<TaskHistoryEntry>,
}

/// The events of `notes` grouped by day, newest day first.
pub fn build_task_history<'note>(
    notes: impl IntoIterator<Item = &'note Note>,
) -> Vec<TaskHistoryDay> {
    let mut events_by_day: BTreeMap<NaiveDate, Vec<TaskHistoryEntry>> = BTreeMap::new();
    for note in notes {
        let title = task_display_title(note);
        for event in known_task_events(&note.metadata) {
            // A locked task shows nothing of its handoffs anywhere else either.
            if note.is_pin_locked() && event.event == TaskHistoryEventKind::HandedOff {
                continue;
            }
            events_by_day
                .entry(event.on)
                .or_default()
                .push(TaskHistoryEntry {
                    note_id: note.id.to_string(),
                    title: title.clone(),
                    event: event.event,
                    follow_up_id: event.follow_up_id.map(|id| id.to_string()),
                    archived: note.metadata.lifecycle.archived,
                });
        }
    }
    events_by_day
        .into_iter()
        .rev()
        .map(|(date, mut events)| {
            events.sort_by_cached_key(|event| event.title.to_lowercase());
            TaskHistoryDay { date, events }
        })
        .collect()
}

/// The recorded events or, for a task last finished before events were recorded, the ones its
/// completion date and handoff records still tell. Every writer starts from these, because
/// reopening clears the completion date.
pub fn known_task_events(metadata: &Metadata) -> Vec<TaskHistoryEvent> {
    if !metadata.task_history.is_empty() {
        return metadata.task_history.clone();
    }
    let finished_as = match metadata.status {
        Some(NoteStatus::Done) => Some(TaskHistoryEventKind::Done),
        Some(NoteStatus::Cancelled) => Some(TaskHistoryEventKind::Cancelled),
        _ => None,
    };
    let completed_on = metadata.dates.completed.as_ref().and_then(|date| date.date);
    let finish = finished_as
        .zip(completed_on)
        .map(|(event, on)| TaskHistoryEvent::new(event, on));
    let handoffs = metadata.handoff.handed_off_to.iter().map(|record| {
        TaskHistoryEvent::handed_off(record.follow_up_id.clone(), record.handed_off_on)
    });
    finish.into_iter().chain(handoffs).collect()
}
