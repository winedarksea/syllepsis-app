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

/** Core's `CoreError::Conflict` reaches the webview as "conflict: ...". */
const CONFLICT_ERROR_PATTERN = /\bconflict:/i;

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
      const changedSince = CONFLICT_ERROR_PATTERN.test(detail ?? summary);
      showToast({
        kind: 'error',
        message: changedSince
          ? `“${title}” changed after it was reopened, so it was left as it is.`
          : `Could not undo reopening “${title}”: ${summary}`,
        detail: detail ?? (changedSince ? summary : undefined),
      });
    }
  };
  showToast({
    kind: 'info',
    message,
    action: { label: 'Undo', accessibleLabel: `Undo: ${message}`, onAction: () => { void undo(); } },
  });
}
