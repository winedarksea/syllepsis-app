// The editor's side of "Finish and create follow-up" (property strip): save the draft first, so
// the items the backend checks are the ones on screen, then write while the save queue is held so
// no autosave lands in between. The editor causes the original's `note-updated` event itself, so
// it is registered as its own (as placement does) instead of reading as an outside change.

import { expectOwnNoteUpdate } from '../lib/ownNoteUpdates';
import type { PlacementEditorSession } from '../placement';
import type { FinishTaskWithFollowUpOutcome } from '../types';

export const FOLLOW_UP_DRAFT_NOT_SAVED_MESSAGE =
  'Your unsaved changes could not be saved, so the task was not finished. Try again once the note saves.';

export async function followUpWriteInEditorSession(
  editorSession: PlacementEditorSession,
  noteId: string,
  write: () => Promise<FinishTaskWithFollowUpOutcome>,
): Promise<FinishTaskWithFollowUpOutcome> {
  if (!(await editorSession.saveDraftFirst())) throw new Error(FOLLOW_UP_DRAFT_NOT_SAVED_MESSAGE);
  return editorSession.runExclusive(async () => {
    const withdrawExpectation = expectOwnNoteUpdate(noteId);
    try {
      return await write();
    } catch (error) {
      withdrawExpectation();
      throw error;
    }
  });
}
