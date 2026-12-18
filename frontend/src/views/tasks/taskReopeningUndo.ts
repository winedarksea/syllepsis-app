// Undo for a task reopened by a quick status change (Tasks list, board menu, board drag, phone
// Move sheet, Notebox row). Reopening clears the completion date for good (core
// `tasks::status_dates`), which the user accepted on condition that a slip is easy to take back:
// this toast is that guard. Core decides whether a reopening happened (from the stored note, not
// from a list that may be stale) and keeps what to restore; the toast holds only its token. The
// editor's property strip has no toast: the change is in plain view there and saved with the note.

import { api } from '../../lib/api';
import { describeError } from '../../lib/describeError';
import { showToast } from '../../lib/toastStore';
import type { NoteDto, WorkflowStatusChangeOutcome } from '../../types';

/** Mirror core `tasks::reopening_undo::REOPENING_UNDO_UNAVAILABLE_MARKER` and
 * `REOPENED_TASK_CHANGED_MARKER`, which start its two refusals (after "conflict: "). */
const REOPENING_UNDO_UNAVAILABLE_MARKER = 'reopening undo unavailable:';
const REOPENED_TASK_CHANGED_MARKER = 'reopened task changed:';

/** Core refused the Undo for good: the toast says why, and offers nothing more. Null for any
 * other failure (a read or save error), after which core keeps the Undo for another try. */
function undoRefusalMessage(title: string, errorText: string): string | null {
  if (errorText.includes(REOPENING_UNDO_UNAVAILABLE_MARKER)) {
    return `This reopening can no longer be undone. “${title}” was left as it is.`;
  }
  if (errorText.includes(REOPENED_TASK_CHANGED_MARKER)) {
    return `“${title}” changed after it was reopened, so it was left as it is.`;
  }
  return null;
}

/** Shows "Reopened “title”" with Undo when core reports that `outcome` reopened a finished task;
 * `onUndone` gets the restored note. Any other change shows nothing. */
export function offerUndoIfReopened(
  title: string,
  outcome: WorkflowStatusChangeOutcome,
  onUndone: (restored: NoteDto) => void,
): void {
  const token = outcome.reopening_undo_token;
  if (!token) return;
  const noteId = outcome.note.id;
  const message = `Reopened “${title}”`;
  const undo = async () => {
    try {
      onUndone(await api.undoTaskReopening(noteId, token));
    } catch (error) {
      const { summary, detail } = describeError(error);
      const refusal = undoRefusalMessage(title, detail ?? summary);
      showToast(refusal
        ? { kind: 'error', message: refusal, detail: detail ?? summary }
        : {
          kind: 'error',
          message: `Could not undo reopening “${title}”: ${summary}`,
          detail,
          action: { label: 'Try again', accessibleLabel: `Try again to undo reopening “${title}”`, onAction: () => { void undo(); } },
        });
    }
  };
  showToast({
    kind: 'info',
    message,
    action: { label: 'Undo', accessibleLabel: `Undo: ${message}`, onAction: () => { void undo(); } },
  });
}
