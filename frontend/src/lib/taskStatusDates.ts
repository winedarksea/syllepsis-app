// Frontend twin of the core's `tasks::status_dates::apply_workflow_status_change`, for the
// editor's status control (which saves through `update_note`, not the board's status command).
// Both paths must give `dates.completed` the same meaning: the day the task last finished,
// present only while it is still Done or Cancelled.
import type { NoteDto, NoteStatus } from '../types';

type NoteDates = NoteDto['metadata']['dates'];

export function isFinishedTaskStatus(status: NoteStatus | null | undefined): boolean {
  return status === 'done' || status === 'cancelled';
}

/** Dates after moving from `previousStatus` to `nextStatus` on `today` (`YYYY-MM-DD`). An existing
 * started/completed date is kept, so Done <-> Cancelled keeps the first finish day. Reopening
 * clears completed here too: `update_note` clears it on disk, but the editor's copy would
 * otherwise still hold the old date and write it back on the next save. */
export function datesAfterWorkflowStatusChange(
  dates: NoteDates,
  previousStatus: NoteStatus | null | undefined,
  nextStatus: NoteStatus | undefined,
  today: string,
): NoteDates {
  const nextDates = { ...dates };
  if (nextStatus === 'active' && !nextDates.started) nextDates.started = { date: today };
  if (isFinishedTaskStatus(nextStatus)) {
    if (!nextDates.completed) nextDates.completed = { date: today };
  } else if (isFinishedTaskStatus(previousStatus)) {
    delete nextDates.completed;
  }
  return nextDates;
}
