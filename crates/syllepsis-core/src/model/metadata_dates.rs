//! Note dates: the system-tracked created/updated pair and the optional task dates, each of
//! which may be absolute or relative to another note ([`FlexDate`]).

use crate::id::NoteId;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A date that is either absolute or expressed relative to another note's date (`+N days`).
/// Resolution of the relative form happens at render time against the anchor note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct FlexDate {
    /// Absolute date, when known/pinned.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub date: Option<NaiveDate>,
    /// Anchor note for a relative date.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub relative_to: Option<NoteId>,
    /// Offset in days from the anchor (may be negative).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub relative_days: Option<i64>,
    /// Flag this date as a reminder.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub reminder: bool,
    /// Keys this build does not know (see [`super::Metadata::extra`]).
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

/// System-tracked and user-optional dates. `created`/`updated` are always present and
/// managed by the app. Task dates distinguish planned and actual starts/ends:
/// `scheduled` is expected start, `started` is actual start, `due` is expected end, and
/// `completed` is actual end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct DateMetadata {
    pub created: DateTime<Utc>,
    pub updated: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub scheduled: Option<FlexDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub started: Option<FlexDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub due: Option<FlexDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub completed: Option<FlexDate>,
    /// Keys this build does not know (see [`super::Metadata::extra`]).
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl DateMetadata {
    /// Fresh dates for a note created now (created == updated).
    pub fn now() -> Self {
        let now = Utc::now();
        DateMetadata {
            created: now,
            updated: now,
            scheduled: None,
            started: None,
            due: None,
            completed: None,
            extra: BTreeMap::new(),
        }
    }
}

impl Default for DateMetadata {
    fn default() -> Self {
        DateMetadata {
            created: DateTime::<Utc>::UNIX_EPOCH,
            updated: DateTime::<Utc>::UNIX_EPOCH,
            scheduled: None,
            started: None,
            due: None,
            completed: None,
            extra: BTreeMap::new(),
        }
    }
}
