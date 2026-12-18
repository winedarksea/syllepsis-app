//! [`TaskEntry`]: one task as the Tasks view, the completion log and the property strip show it,
//! without its body.

use std::sync::LazyLock;

use chrono::{DateTime, NaiveDate, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};

use super::status_dates::is_finished_task_status;
use crate::app::commands::NOTE_TITLE_ENTRY_BODY_LINE_MAX_CHARS;
use crate::markdown::{checklist_summary, ChecklistProgress};
use crate::model::{
    ClassificationKind, FlexDate, Note, NoteStatus, Priority, TaskContinuationRecord, TaskHandoff,
    TaskHandoffRecord,
};

/// Markdown that opens a first line but is not part of what the line says: a heading's `#`s, a
/// blockquote's `>`, a list bullet or number, and a checkbox. Stripped from the fallback title.
/// The checkbox may end the line (`- [ ]` with nothing typed yet), so a bare one strips to empty
/// and the title falls through to the next line instead of reading `[ ]`.
static LEADING_LINE_MARKUP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:#{1,6}\s+|[\s>]*(?:(?:[-*+]|\d+[.)])\s+)?(?:\[.\](?:\s+|$))?)")
        .expect("leading line markup regex")
});

/// A note is a task when it is classified as a to-do or carries any workflow status.
pub fn note_is_task(note: &Note) -> bool {
    note.metadata.classification.kind == ClassificationKind::Todo || note.metadata.status.is_some()
}

/// One task note's list/board fields. Dates are the absolute part of each [`FlexDate`]; a date
/// set only relative to another note is `None` here (as in book statistics), since resolving it
/// needs the anchor note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TaskEntry {
    pub id: String,
    /// The note's title, or its body's first line without list/checkbox/heading markup when the
    /// title is blank. A PIN-locked note's body is ciphertext, so it falls back to nothing.
    pub title: String,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub status: Option<NoteStatus>,
    pub kind: ClassificationKind,
    pub priority: Priority,
    pub starred: bool,
    pub categories: Vec<String>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub scheduled: Option<NaiveDate>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub started: Option<NaiveDate>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub due: Option<NaiveDate>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub completed: Option<NaiveDate>,
    pub updated: DateTime<Utc>,
    /// Checklist items in the body. `None` when it has none, or is PIN-locked (unreadable).
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub progress: Option<ChecklistProgress>,
    /// Text of the next unchecked item (see [`crate::markdown::ChecklistSummary`]); `None` when
    /// nothing is open, the open items are blank, or `progress` is absent.
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub next_open_item: Option<String>,
    /// The latest follow-up this task was finished into. `None` for a task finished without one
    /// (or before records were kept), and for a PIN-locked note.
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub handoff: Option<TaskHandoffRecord>,
    /// On a follow-up, the task it continues; `None` as for `handoff`.
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub continues: Option<TaskContinuationRecord>,
    /// Finished at least `cleanup.todo_archive_days` ago. Display-only: the UI folds these under
    /// "Archived (n)"; nothing is written to the note because of it.
    pub aged_out: bool,
    /// The note is archived (`lifecycle.archived`), unrelated to `aged_out`. Only the completion
    /// log asked to include archived tasks lists such entries; every other listing leaves them out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub archived: bool,
}

impl TaskEntry {
    pub fn from_note(note: &Note, today: NaiveDate, todo_archive_days: u32) -> Self {
        let dates = &note.metadata.dates;
        let classification = &note.metadata.classification;
        let completed = absolute_date(dates.completed.as_ref());
        // Counts say something about a body, so a locked note shows none of them.
        let (checklist, handoff) = if note.is_pin_locked() {
            (None, TaskHandoff::default())
        } else {
            (checklist_summary(&note.body), note.metadata.handoff.clone())
        };
        TaskEntry {
            id: note.id.to_string(),
            title: task_display_title(note),
            status: note.metadata.status,
            kind: classification.kind,
            priority: classification.priority,
            starred: classification.starred,
            categories: note.categories.clone(),
            scheduled: absolute_date(dates.scheduled.as_ref()),
            started: absolute_date(dates.started.as_ref()),
            due: absolute_date(dates.due.as_ref()),
            completed,
            updated: dates.updated,
            progress: checklist.as_ref().map(|summary| summary.progress()),
            next_open_item: checklist.and_then(|summary| summary.next_open_item),
            handoff: handoff.latest().cloned(),
            continues: handoff.continues,
            aged_out: finished_task_is_aged_out(
                note.metadata.status,
                completed,
                today,
                todo_archive_days,
            ),
            archived: note.metadata.lifecycle.archived,
        }
    }
}

/// See [`TaskEntry::aged_out`]. A finished task with no absolute completion date (finished
/// before dates were stamped, or set in another editor) is never aged out: its age is unknown.
pub fn finished_task_is_aged_out(
    status: Option<NoteStatus>,
    completed: Option<NaiveDate>,
    today: NaiveDate,
    todo_archive_days: u32,
) -> bool {
    if !is_finished_task_status(status) {
        return false;
    }
    completed.is_some_and(|completed_date| {
        (today - completed_date).num_days() >= i64::from(todo_archive_days)
    })
}

fn absolute_date(flex_date: Option<&FlexDate>) -> Option<NaiveDate> {
    flex_date.and_then(|flex_date| flex_date.date)
}

pub(super) fn task_display_title(note: &Note) -> String {
    let title = note.title.trim();
    if !title.is_empty() || note.is_pin_locked() {
        return title.to_string();
    }
    note.body
        .lines()
        .map(|line| LEADING_LINE_MARKUP_RE.replace(line, "").trim().to_string())
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .chars()
        .take(NOTE_TITLE_ENTRY_BODY_LINE_MAX_CHARS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ObjectType;

    fn date(month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, month, day).unwrap()
    }

    fn untitled_note_with_body(body: &str) -> Note {
        let mut note = Note::new(ObjectType::Note, "", "syllepsis_001");
        note.body = body.to_string();
        note
    }

    #[test]
    fn aged_out_counts_whole_days_since_completion_against_the_archive_setting() {
        let done = Some(NoteStatus::Done);
        let today = date(7, 15);
        assert!(!finished_task_is_aged_out(
            done,
            Some(date(7, 2)),
            today,
            14
        ));
        assert!(finished_task_is_aged_out(done, Some(date(7, 1)), today, 14));
        assert!(finished_task_is_aged_out(
            Some(NoteStatus::Cancelled),
            Some(today),
            today,
            0
        ));
        assert!(!finished_task_is_aged_out(done, None, today, 0));
        assert!(!finished_task_is_aged_out(
            Some(NoteStatus::Open),
            Some(date(1, 1)),
            today,
            14
        ));
    }

    #[test]
    fn untitled_task_title_is_the_first_body_line_without_markup() {
        let note = untitled_note_with_body("\n- [ ] call the plumber\n- [ ] second\n");
        assert_eq!(task_display_title(&note), "call the plumber");
        let heading = untitled_note_with_body("## Trial 4 setup\nbody");
        assert_eq!(task_display_title(&heading), "Trial 4 setup");
        let bare_checkbox = untitled_note_with_body("- [ ] \nreal words");
        assert_eq!(task_display_title(&bare_checkbox), "real words");
        let bare_checkbox_no_space = untitled_note_with_body("- [ ]\n- [ ] buy rope\n");
        assert_eq!(task_display_title(&bare_checkbox_no_space), "buy rope");
        let bare_checked_box = untitled_note_with_body("[x]\nreal words");
        assert_eq!(task_display_title(&bare_checked_box), "real words");
        let bullet_only_checkbox = untitled_note_with_body("* [x]\r\nreal words");
        assert_eq!(task_display_title(&bullet_only_checkbox), "real words");
    }
}
