//! The record of a task finished into a follow-up: where the unfinished work went, kept on both
//! notes. The original's body is never edited by a handoff, so without this a finished task still
//! reads "1/3" and nothing says the other two items moved on.
//!
//! Backend-owned: `app::tasks::follow_up` writes it from the stored checklist, reopening the task
//! marks it ([`TaskHandoff::mark_latest_reopened`]), and an editor save keeps the stored value.
//! It holds ids, dates and counts, never item text.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::is_default;
use crate::id::NoteId;

/// Both ends of a task handoff. Empty (and omitted from the frontmatter) for every other note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TaskHandoff {
    /// Follow-ups this task was finished into, oldest first. More than one only when the task was
    /// reopened and finished into another follow-up later.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub handed_off_to: Vec<TaskHandoffRecord>,
    /// Set on a follow-up: the task it continues.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub continues: Option<TaskContinuationRecord>,
    /// Keys this build does not know (see [`super::Metadata::extra`]).
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

/// One handoff as the finished task records it: a dated fact about that day, so later edits to
/// either checklist do not change it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TaskHandoffRecord {
    pub follow_up_id: NoteId,
    /// The user's local day.
    pub handed_off_on: NaiveDate,
    /// Items checked off in this task when it was finished.
    pub completed_count: u32,
    /// Unchecked items copied into the follow-up.
    pub carried_count: u32,
    /// Items newly written for the follow-up.
    pub new_count: u32,
    /// Unchecked items that were not copied. Blank and cancelled items are not counted.
    pub left_behind_count: u32,
    /// The task was reopened after this handoff, so the counts are history and no longer say how
    /// the task stands, even if it is finished again without a follow-up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub reopened: bool,
    /// Keys this build does not know (see [`super::Metadata::extra`]).
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

/// The same handoff as the follow-up records it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TaskContinuationRecord {
    pub original_id: NoteId,
    /// The user's local day.
    pub created_on: NaiveDate,
    /// Items copied from the original.
    pub copied_count: u32,
    /// Items newly written for this follow-up.
    pub new_count: u32,
    /// Keys this build does not know (see [`super::Metadata::extra`]).
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl TaskHandoff {
    pub fn is_empty(&self) -> bool {
        is_default(self)
    }

    pub fn latest(&self) -> Option<&TaskHandoffRecord> {
        self.handed_off_to.last()
    }

    /// Add `record`, replacing one for the same follow-up, so a retried finish records it once.
    pub fn record_handoff(&mut self, record: TaskHandoffRecord) {
        self.handed_off_to
            .retain(|existing| !existing.follow_up_id.same_identity(&record.follow_up_id));
        self.handed_off_to.push(record);
    }

    /// The task was reopened: see [`TaskHandoffRecord::reopened`].
    pub fn mark_latest_reopened(&mut self) {
        if let Some(latest) = self.handed_off_to.last_mut() {
            latest.reopened = true;
        }
    }

    /// Every unknown-key map in this section, for the API boundary (the stored section is put
    /// back whole on a save, so there is no matching restore).
    pub(super) fn clear_unknown_keys(&mut self) {
        self.extra.clear();
        for record in &mut self.handed_off_to {
            record.extra.clear();
        }
        if let Some(continues) = self.continues.as_mut() {
            continues.extra.clear();
        }
    }
}
