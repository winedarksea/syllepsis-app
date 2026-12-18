// Undo for a task reopened by a quick status change (Tasks list, board menu, board drag, phone
// Move sheet, Notebox row). Reopening clears the completion date for good (core
// `tasks::status_dates`), which the user accepted on condition that a slip is easy to take back:
// this toast is that guard. Its Undo sends back the dates the task had, since marking it Done
// again would stamp today as the completion day. The editor's property strip has no toast: the
// change is in plain view there and only saved with the note.

import { api } from '../../lib/api';
import { showErrorToast, showToast } from '../../lib/toastStore';
import type { NoteDto, NoteStatus } from '../../types';
import { isFinishedTask } from './taskModel';

/** What the list showed before the status change: the dates are the absolute ones it held. */
export interface TaskBeforeStatusChange {
  noteId: string;
  title: string;
  status: NoteStatus | null;
  completed: string | null;
  started: string | null;
}

/** Shows "Reopened “title”" with Undo when `saved` (the status command's answer) reopened a
 * finished task; `onUndone` gets the restored note. Any other change shows nothing. */
export function offerUndoIfReopened(
  before: TaskBeforeStatusChange,
  saved: NoteDto,
  onUndone: (restored: NoteDto) => void,
): void {
  const reopenedStatus = saved.metadata.status ?? null;
  if (!isFinishedTask({ status: before.status }) || isFinishedTask({ status: reopenedStatus })) return;
  const previousStatus = before.status as NoteStatus;
  const message = `Reopened “${before.title}”`;
  const undo = async () => {
    try {
      onUndone(await api.undoTaskReopening({
        note_id: before.noteId,
        previous_status: previousStatus,
        previous_completed: before.completed,
        previous_started: before.started,
        reopened_status: reopenedStatus,
      }));
    } catch (error) {
      showErrorToast(error, `Could not undo reopening “${before.title}”`);
    }
  };
  showToast({
    kind: 'info',
    message,
    action: { label: 'Undo', accessibleLabel: `Undo: ${message}`, onAction: () => { void undo(); } },
  });
}
