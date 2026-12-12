// Leaving a note created this session that the writer never touched moves it to Trash (recoverable,
// with Undo), so a stray "New note" does not linger as an empty row. Every check errs towards
// keeping the note: no snapshot, unsaved work, a placement in progress, a read that fails or any
// difference from the creation snapshot all keep it.

import { api } from './api';
import { noteStructureMayHaveChanged } from './bookOrderStore';
import { creationSnapshotOf, forgetCreationSnapshot, storedNoteIsUntouchedSinceCreation } from './newNoteCreationSnapshots';
import { refreshSidebarSummary } from './sidebarRefresh';
import { showErrorToast, showToast } from './toastStore';
import { usePlaceInBookDialogStore } from '../placement/placeInBookDialogStore';

export const EMPTY_NOTE_DISCARDED_MESSAGE = 'Empty note discarded';
export const DISCARDED_NOTE_RESTORED_MESSAGE = 'Note restored';

export interface DiscardUntouchedNewNoteRequest {
  noteId: string;
  /** True while the note is being worked on: unsaved text, a pending save, or the editor shows it
   * again. Checked before the read, after it, and after the trash write (which is then undone). */
  noteIsInUse: () => boolean;
  /** The editor already left the note, so the workspace's own refresh on leaving has passed. */
  refreshSidebarAfterwards: boolean;
}

const discardsInProgress = new Set<string>();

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
export async function discardNoteIfUntouchedSinceCreation(request: DiscardUntouchedNewNoteRequest): Promise<void> {
  const { noteId, noteIsInUse } = request;
  const snapshot = creationSnapshotOf(noteId);
  if (!snapshot || discardsInProgress.has(noteId)) return;
  if (noteIsInUse() || placementIsPendingFor(noteId)) return;
  discardsInProgress.add(noteId);
  try {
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
    if (request.refreshSidebarAfterwards) refreshSidebarSummary();
    showToast({
      kind: 'info',
      message: EMPTY_NOTE_DISCARDED_MESSAGE,
      action: { label: 'Undo', onAction: () => restoreDiscardedNote(noteId, true) },
    });
  } finally {
    discardsInProgress.delete(noteId);
  }
}
