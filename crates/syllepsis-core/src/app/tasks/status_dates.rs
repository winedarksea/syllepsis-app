//! How a task's status change moves its dates. One rule set for every write path (the board's
//! workflow command and an editor save), so `dates.completed` means the same thing everywhere:
//! the day the task last finished, present only while it is still finished.

use chrono::NaiveDate;

use crate::error::{CoreError, CoreResult};
use crate::model::{FlexDate, Metadata, NoteStatus};

/// Done and Cancelled both end a task: each carries `dates.completed` (its actual end).
pub fn is_finished_task_status(status: Option<NoteStatus>) -> bool {
    matches!(status, Some(NoteStatus::Done | NoteStatus::Cancelled))
}

/// Parse the client's local calendar date (`YYYY-MM-DD`). The client sends it because "today"
/// is the user's day, not the UTC day the backend would otherwise pick.
pub fn parse_client_local_date(today_date: &str) -> CoreResult<NaiveDate> {
    NaiveDate::parse_from_str(today_date, "%Y-%m-%d").map_err(|error| {
        CoreError::InvalidBook(format!("invalid local date '{today_date}': {error}"))
    })
}

/// Set `new_status` and stamp the dates it implies: entering Active records `started`, entering
/// Done or Cancelled records `completed`, and an existing date is kept (it is the earlier, real
/// one). Leaving Done/Cancelled for an open status clears `completed` (see
/// [`record_reopening_of_finished_task`]).
pub fn apply_workflow_status_change(
    metadata: &mut Metadata,
    new_status: Option<NoteStatus>,
    today: NaiveDate,
) {
    let previous_status = metadata.status;
    metadata.status = new_status;
    if new_status == Some(NoteStatus::Active) && metadata.dates.started.is_none() {
        metadata.dates.started = Some(absolute_flex_date(today));
    }
    if is_finished_task_status(new_status) && metadata.dates.completed.is_none() {
        metadata.dates.completed = Some(absolute_flex_date(today));
    }
    record_reopening_of_finished_task(previous_status, metadata);
}

/// Reopening a finished task (Done/Cancelled to anything else, including no status) clears
/// `completed`, so the completion log lists only work that is complete now. No completion
/// history is kept (plan decision, 2026-12-12). Moving between Done and Cancelled keeps it.
/// The latest handoff record stays (the follow-up exists) but is marked as reopened after.
pub fn record_reopening_of_finished_task(
    previous_status: Option<NoteStatus>,
    metadata: &mut Metadata,
) {
    if is_finished_task_status(previous_status) && !is_finished_task_status(metadata.status) {
        metadata.dates.completed = None;
        metadata.handoff.mark_latest_reopened();
    }
}

fn absolute_flex_date(date: NaiveDate) -> FlexDate {
    FlexDate {
        date: Some(date),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(day_of_month: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 7, day_of_month).unwrap()
    }

    #[test]
    fn cancelling_stamps_completed_and_reopening_a_cancelled_task_clears_it() {
        let mut metadata = Metadata::now();
        apply_workflow_status_change(&mut metadata, Some(NoteStatus::Cancelled), day(3));
        assert_eq!(
            metadata.dates.completed.as_ref().unwrap().date,
            Some(day(3))
        );

        apply_workflow_status_change(&mut metadata, Some(NoteStatus::Deferred), day(4));
        assert!(metadata.dates.completed.is_none());
    }

    #[test]
    fn moving_between_done_and_cancelled_keeps_the_first_completion_date() {
        let mut metadata = Metadata::now();
        apply_workflow_status_change(&mut metadata, Some(NoteStatus::Done), day(1));
        apply_workflow_status_change(&mut metadata, Some(NoteStatus::Cancelled), day(5));
        assert_eq!(
            metadata.dates.completed.as_ref().unwrap().date,
            Some(day(1))
        );
    }

    #[test]
    fn reopening_check_ignores_notes_that_were_never_finished() {
        let mut metadata = Metadata::now();
        metadata.status = Some(NoteStatus::Open);
        metadata.dates.completed = Some(absolute_flex_date(day(2)));
        record_reopening_of_finished_task(Some(NoteStatus::Active), &mut metadata);
        assert!(metadata.dates.completed.is_some());
    }

    #[test]
    fn client_local_date_rejects_garbage() {
        assert_eq!(parse_client_local_date("2026-07-09").unwrap(), day(9));
        assert!(parse_client_local_date("07/09/2026").is_err());
    }
}
