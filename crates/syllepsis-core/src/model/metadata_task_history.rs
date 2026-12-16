//! What happened to a task and when: finished, cancelled, handed to a follow-up, reopened. The
//! current status only says how the task stands now, and reopening clears its completion date, so
//! without this a changelog would lose every task that was reopened.
//!
//! Backend-owned and append-only: `app::tasks::status_dates` and `app::tasks::follow_up` add to
//! it, an editor save keeps the stored value, and the API never sends it with a note. It lives on
//! the note, so it syncs, trashes and deletes with it. Ids and dates only, never text.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::id::NoteId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum TaskHistoryEventKind {
    Done,
    Cancelled,
    HandedOff,
    Reopened,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskHistoryEvent {
    pub event: TaskHistoryEventKind,
    /// The user's local day.
    pub on: NaiveDate,
    /// For [`TaskHistoryEventKind::HandedOff`]: where the work went.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_up_id: Option<NoteId>,
    /// Keys this build does not know (see [`super::Metadata::extra`]).
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl TaskHistoryEvent {
    pub fn new(event: TaskHistoryEventKind, on: NaiveDate) -> Self {
        TaskHistoryEvent {
            event,
            on,
            follow_up_id: None,
            extra: BTreeMap::new(),
        }
    }

    pub fn handed_off(follow_up_id: NoteId, on: NaiveDate) -> Self {
        TaskHistoryEvent {
            follow_up_id: Some(follow_up_id),
            ..Self::new(TaskHistoryEventKind::HandedOff, on)
        }
    }
}
