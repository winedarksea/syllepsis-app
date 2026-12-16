// Words and rules for a task handoff ("Finish and create follow-up"): what the finished task and
// its follow-up say about the items that moved, and when a follow-up can be offered. The counts are
// the backend's dated record (core app::tasks::handoff_record), never worked out from today's
// checklists, which either side may have changed since.

import { formatDateTime } from '../../lib/formatDate';
import { isFinishedTaskStatus } from '../../lib/taskStatusDates';
import type { NoteStatus, TaskContinuationRecord, TaskHandoffRecord } from '../../types';
import { TASK_STATUS_LABELS } from './taskModel';

const FACT_SEPARATOR = ' · ';

export type HandoffCounts = Pick<
  TaskHandoffRecord, 'completed_count' | 'carried_count' | 'new_count' | 'left_behind_count'
>;
export type ContinuationCounts = Pick<TaskContinuationRecord, 'copied_count' | 'new_count'>;

/** Whether the record still describes the task: it is finished and was not reopened since. */
export function handoffIsCurrent(
  status: NoteStatus | null | undefined,
  handoff: TaskHandoffRecord | null | undefined,
): boolean {
  return !!handoff && !handoff.reopened && isFinishedTaskStatus(status);
}

/** "1 completed · 1 copied · 1 left behind · 1 new"; zero counts are left out. */
export function describeHandoffCounts(counts: HandoffCounts): string {
  return [
    counts.completed_count > 0 && `${counts.completed_count} completed`,
    counts.carried_count > 0 && `${counts.carried_count} copied`,
    counts.left_behind_count > 0 && `${counts.left_behind_count} left behind`,
    counts.new_count > 0 && `${counts.new_count} new`,
  ].filter(Boolean).join(FACT_SEPARATOR);
}

/** "2 copied + 1 new": what a follow-up started with. */
export function describeContinuationCounts(counts: ContinuationCounts): string {
  return [
    counts.copied_count > 0 && `${counts.copied_count} copied`,
    counts.new_count > 0 && `${counts.new_count} new`,
  ].filter(Boolean).join(' + ');
}

/** "2 copied + 1 new · 0 left behind": what finishing now would do. Nothing left behind is said too,
 * since that is what the writer checks before closing the task. */
export function describeFollowUpOutcome(counts: { copied: number; added: number; leftBehind: number }): string {
  const started = describeContinuationCounts({ copied_count: counts.copied, new_count: counts.added });
  return `${started}${FACT_SEPARATOR}${counts.leftBehind} left behind`;
}

/** The finished task's line. After a reopening the counts are history, so only the fact and the
 * day of the handoff are stated. */
export function handoffLineText(status: NoteStatus | null | undefined, handoff: TaskHandoffRecord): string {
  if (!handoffIsCurrent(status, handoff)) {
    return `Handed off ${formatDateTime(handoff.handed_off_on, 'day')}, then reopened`;
  }
  return [TASK_STATUS_LABELS[status ?? 'none'], describeHandoffCounts(handoff)].filter(Boolean).join(FACT_SEPARATOR);
}

/** The follow-up's line. */
export function continuationLineText(continues: TaskContinuationRecord): string {
  return `Follow-up: ${describeContinuationCounts(continues)}`;
}

/**
 * The menu label offering a follow-up beside the plain statuses, or null where it has no place: a
 * cancelled task (it would turn into a done one), or a task whose handoff is still current (its
 * open items already live in that follow-up, so a second copy would duplicate them).
 */
export function followUpChoiceLabel(
  status: NoteStatus | null | undefined,
  handoff: TaskHandoffRecord | null | undefined,
): string | null {
  if (status === 'cancelled' || handoffIsCurrent(status, handoff)) return null;
  return status === 'done' ? 'Add a follow-up…' : 'Finish with follow-up…';
}
