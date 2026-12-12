// The dialog's only writes. With an editor session the sequence is: save the draft, hold the save
// queue, write once, hand the saved note to the editor, release. Holding the queue is what stops
// an autosave that still carries the old `prior` from landing after the placement and undoing it.

import { api } from '../lib/api';
import { describeError } from '../lib/describeError';
import { showToast } from '../lib/toastStore';
import type { NoteDto } from '../types';
import { expectOwnNoteUpdate } from '../lib/ownNoteUpdates';
import { placementApi } from '../lib/placementApi';
import type { NoteRemoval, PlaceNoteResult, PlacementTarget, RemovalScope } from '../types/placement';
import type { PlacementEditorSession } from './placeInBookTypes';

export const REMOVED_BUT_NOT_RELOADED_MESSAGE = 'Removed from book; reopen the note to see it.';

export const DRAFT_NOT_SAVED_MESSAGE =
  'Your unsaved changes could not be saved, so nothing was changed in the book. Try again once the note saves.';

/** Thrown when the editor could not save its draft; nothing was written. */
export class PlacementDraftNotSavedError extends Error {
  constructor() {
    super(DRAFT_NOT_SAVED_MESSAGE);
    this.name = 'PlacementDraftNotSavedError';
  }
}

/** Expect the event this window's write causes for `noteId`, run `write`, and withdraw the
 * expectation if the write failed (no event will come). */
async function writeExpectingOwnUpdate<Result>(noteId: string, write: () => Promise<Result>): Promise<Result> {
  const withdrawExpectation = expectOwnNoteUpdate(noteId);
  try {
    return await write();
  } catch (error) {
    withdrawExpectation();
    throw error;
  }
}

async function runInEditorSession<Result>(
  editorSession: PlacementEditorSession,
  work: () => Promise<Result>,
): Promise<Result> {
  if (!(await editorSession.saveDraftFirst())) throw new PlacementDraftNotSavedError();
  return editorSession.runExclusive(work);
}

export interface PlacementCommit {
  noteId: string;
  target: PlacementTarget;
  addCategory: string | null;
  editorSession?: PlacementEditorSession;
}

export async function commitNotePlacement({ noteId, target, addCategory, editorSession }: PlacementCommit): Promise<PlaceNoteResult> {
  // Without an editor nothing applies the result here, so the `note-updated` event must reach
  // whatever shows the note (it is not marked as our own).
  if (!editorSession) return placementApi.placeNote(noteId, target, addCategory);
  return runInEditorSession(editorSession, async () => {
    const result = await writeExpectingOwnUpdate(noteId, () => placementApi.placeNote(noteId, target, addCategory));
    editorSession.applyPlacedNote(result.note);
    return result;
  });
}

export interface RemovalCommit {
  noteId: string;
  scope: RemovalScope;
  editorSession?: PlacementEditorSession;
}

export async function commitNoteRemoval({ noteId, scope, editorSession }: RemovalCommit): Promise<NoteRemoval> {
  if (!editorSession) return placementApi.removeNoteFromBook(noteId, scope);
  return runInEditorSession(editorSession, async () => {
    const withdrawExpectation = expectOwnNoteUpdate(noteId);
    let removal: NoteRemoval;
    try {
      removal = await placementApi.removeNoteFromBook(noteId, scope);
    } catch (error) {
      withdrawExpectation();
      throw error;
    }
    if (!removal.saved_note_ids.includes(noteId)) {
      withdrawExpectation();
      return removal;
    }
    // The removal reply carries ids only; read the saved note back (still inside the hold) so
    // the editor adopts its cleared `prior` before any autosave can run.
    let savedNote: NoteDto;
    try {
      savedNote = await api.getNote(noteId);
    } catch (error) {
      // The removal is done and must not be offered again: report it as done, and let the
      // `note-updated` event (no longer marked as our own) reload the editor.
      withdrawExpectation();
      const described = describeError(error);
      showToast({ kind: 'info', message: REMOVED_BUT_NOT_RELOADED_MESSAGE, detail: described.detail ?? described.summary });
      return removal;
    }
    editorSession.applyPlacedNote(savedNote);
    return removal;
  });
}
