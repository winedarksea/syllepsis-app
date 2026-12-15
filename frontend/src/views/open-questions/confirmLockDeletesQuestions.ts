// PIN-locking a note deletes the questions about it (core does this: a question is stored as plain
// text), so the writer is told before that happens.

import { api } from '../../lib/api';
import { requestConfirmation } from '../../lib/confirmDialogStore';

const REASON = 'Their text is not encrypted and may quote the note.';

/** Resolves true when the lock may go ahead: no question to lose, or the writer agreed. Resolved
 * questions count too, because they are deleted with the rest. */
export async function confirmLockDeletesQuestions(noteId: string): Promise<boolean> {
  let message: string;
  try {
    const questions = await api.listOpenQuestions();
    const count = questions.filter(({ first, second }) => first.note_id === noteId || second.note_id === noteId).length;
    if (count === 0) return true;
    const aboutNote = count === 1
      ? 'the 1 question for review about this note. Its text is not encrypted and may quote the note.'
      : `the ${count} questions for review about this note. ${REASON}`;
    message = `Locking permanently deletes ${aboutNote}`;
  } catch (error) {
    console.error('could not look up the questions about a note before locking it', error);
    message = `Any questions for review about this note could not be looked up. Locking permanently deletes them. ${REASON}`;
  }
  return requestConfirmation({ message, confirmLabel: 'Lock and delete', destructive: true });
}
