//! The completion log: finished tasks grouped by the day they were completed, newest first.
//! Read-only; Book View's "Completion log" option renders it.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::entry::TaskEntry;
use super::history::TaskHistoryDay;
use crate::model::NoteStatus;

/// Done tasks completed on one day, by title.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CompletionLogDay {
    pub date: NaiveDate,
    pub tasks: Vec<TaskEntry>,
}

/// Every finished task, split three ways. Cancelled work is listed apart so the log reads as
/// what got done; it is still shown (newest first) because dropping work is a decision too.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CompletionLog {
    /// Done tasks with an absolute completion date, newest day first.
    pub days: Vec<CompletionLogDay>,
    /// Done tasks with no absolute completion date (finished in another editor, or before dates
    /// were stamped). Listed rather than dropped so no finished work silently disappears.
    pub done_without_date: Vec<TaskEntry>,
    /// Cancelled tasks, newest completion first, undated ones last.
    pub cancelled: Vec<TaskEntry>,
    /// What happened to every visible task, newest day first. Keeps tasks reopened since, which the
    /// lists above drop.
    pub history: Vec<TaskHistoryDay>,
}

/// Group `tasks` (any task entries; unfinished ones are skipped) into a [`CompletionLog`].
pub fn build_completion_log(tasks: Vec<TaskEntry>) -> CompletionLog {
    let mut done_by_day: BTreeMap<NaiveDate, Vec<TaskEntry>> = BTreeMap::new();
    let mut log = CompletionLog::default();
    for task in tasks {
        match (task.status, task.completed) {
            (Some(NoteStatus::Done), Some(completed)) => {
                done_by_day.entry(completed).or_default().push(task)
            }
            (Some(NoteStatus::Done), None) => log.done_without_date.push(task),
            (Some(NoteStatus::Cancelled), _) => log.cancelled.push(task),
            _ => {}
        }
    }
    log.days = done_by_day
        .into_iter()
        .rev()
        .map(|(date, mut tasks)| {
            sort_by_title(&mut tasks);
            CompletionLogDay { date, tasks }
        })
        .collect();
    sort_by_title(&mut log.done_without_date);
    // `Option` orders `None` first, so reversing puts undated cancellations last.
    log.cancelled.sort_by(|left, right| {
        Reverse(left.completed)
            .cmp(&Reverse(right.completed))
            .then_with(|| title_sort_key(left).cmp(&title_sort_key(right)))
    });
    log
}

fn sort_by_title(tasks: &mut [TaskEntry]) {
    tasks.sort_by_cached_key(title_sort_key);
}

fn title_sort_key(task: &TaskEntry) -> String {
    task.title.to_lowercase()
}
