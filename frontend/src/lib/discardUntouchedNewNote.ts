// Leaving a note created this session that the writer never touched moves it to Trash (recoverable,
// with Undo), so a stray "New note" does not linger as an empty row. Every check errs towards
// keeping the note: no snapshot, unsaved work, a placement in progress, a read that fails or any
// difference from the creation snapshot all keep it.

import { api } from './api';
import { noteStructureMayHaveChanged } from './bookOrderStore';
import { markNoteLeftSequence } from './editorNoteSequenceStore';
import {
  creationSnapshotOf, forgetCreationSnapshot, storedNoteIsUntouchedSinceCreation, type NewNoteCreationSnapshot,
} from './newNoteCreationSnapshots';
import { refreshSidebarSummary } from './sidebarRefresh';
import { showErrorToast, showToast } from './toastStore';
import { usePlaceInBookDialogStore } from '../placement/placeInBookDialogStore';

export const EMPTY_NOTE_DISCARDED_MESSAGE = 'Empty note discarded';
export const DISCARDED_NOTE_RESTORED_MESSAGE = 'Note restored';
export const UNDO_DISCARD_ACCESSIBLE_LABEL = 'Undo: restore the discarded note';

export interface DiscardUntouchedNewNoteRequest {
  noteId: string;
  /** True while the note is being worked on: unsaved text, a pending save, or the editor shows it
   * again. Checked before the read, after it, and after the trash write (which is then undone). */
  noteIsInUse: () => boolean;
  /** The editor already left the note, so the workspace's own refresh on leaving has passed. */
  refreshSidebarAfterwards: boolean;
}

/** Running discards by note id: a second caller (Back pressed during a background discard) awaits
 * the same run, so it never moves on before the trash write settled. */
const discardsInProgress = new Map<string, Promise<void>>();

/** Settles with the discard running for `noteId`, at once when none is. Until then the stored note
 * looks alive although it is on its way to Trash, so a list about to show it waits here. */
export function whenNoteDiscardSettles(noteId: string): Promise<void> {
  return discardsInProgress.get(noteId) ?? Promise.resolve();
}

export function noteDiscardIsInProgress(noteId: string): boolean {
  return discardsInProgress.has(noteId);
}

function placementIsPendingFor(noteId: string): boolean {
  const { pendingRequests, committingRequests } = usePlaceInBookDialogStore.getState();
  return [...pendingRequests, ...committingRequests].some((request) => request.noteId === noteId);
}

/** `announce`: the writer pressed Undo (a silent restore follows a discard they never saw). */
function restoreDiscardedNote(noteId: string, announce: boolean) {
  api.restoreNote(noteId)
    .then((restored) => {
      noteStructureMayHaveChanged();
      refreshSidebarSummary();
      if (announce || restored.restore_notice) {
        showToast({ kind: 'success', message: restored.restore_notice ?? DISCARDED_NOTE_RESTORED_MESSAGE });
      }
    })
    .catch((error) => showErrorToast(error, 'Could not restore the note from Trash'));
}

/** Resolves once the note was discarded or kept; never rejects. */
export function discardNoteIfUntouchedSinceCreation(request: DiscardUntouchedNewNoteRequest): Promise<void> {
  const running = discardsInProgress.get(request.noteId);
  if (running) return running;
  const snapshot = creationSnapshotOf(request.noteId);
  if (!snapshot || request.noteIsInUse() || placementIsPendingFor(request.noteId)) return Promise.resolve();
  const discard = discardCheckedNote(request, snapshot).finally(() => discardsInProgress.delete(request.noteId));
  discardsInProgress.set(request.noteId, discard);
  return discard;
}

async function discardCheckedNote(request: DiscardUntouchedNewNoteRequest, snapshot: NewNoteCreationSnapshot): Promise<void> {
  const { noteId, noteIsInUse } = request;
  let stored;
  try {
    stored = await api.getNote(noteId);
  } catch {
    // Cannot prove it untouched: keep it, and do not try again.
    forgetCreationSnapshot(noteId);
    return;
  }
  // In use again: keep the snapshot, leaving it untouched later can still discard it.
  if (noteIsInUse() || placementIsPendingFor(noteId)) return;
  if (creationSnapshotOf(noteId) !== snapshot || !storedNoteIsUntouchedSinceCreation(stored, snapshot.note)) {
    forgetCreationSnapshot(noteId);
    return;
  }
  forgetCreationSnapshot(noteId);
  try {
    await api.requestDeletion(noteId);
  } catch (error) {
    console.warn('Could not move an untouched new note to Trash; it is kept.', error);
    return;
  }
  if (noteIsInUse()) {
    // The writer came back to it while it was being trashed: put it back at once.
    restoreDiscardedNote(noteId, false);
    return;
  }
  // A list the editor walks (triage loop) must not lead back to it.
  markNoteLeftSequence(noteId);
  if (request.refreshSidebarAfterwards) refreshSidebarSummary();
  showToast({
    kind: 'info',
    message: EMPTY_NOTE_DISCARDED_MESSAGE,
    action: {
      label: 'Undo',
      accessibleLabel: UNDO_DISCARD_ACCESSIBLE_LABEL,
      onAction: () => restoreDiscardedNote(noteId, true),
    },
  });
}
