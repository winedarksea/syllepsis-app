// "Open in that book" from an other-books search hit: switch to the hit's book, then open the note.
// The switch is the launcher's own path (openBookAtPathWithNotices + setBook), which gives the new
// book a clean per-book slate; the note opens in Read mode afterwards. The editor is not mounted
// while Search is shown, but its unmount flush may still be saving (or queued behind a slow save):
// that save must land before api.openBook swaps the backend, or it would fail against the new book.
// Queued checklist ticks (views/tasks/checklistTickQueue.ts) must land first for the same reason.
// This is the same save-before-switch guarantee Workspace.handleSwitchBook gives.

import { awaitAllPendingNoteSaves } from '../editor/serializedSave';
import { awaitAllPendingChecklistTicks } from '../views/tasks/checklistTickQueue';
import { openBookAtPathWithNotices } from './openBookAtPath';
import { useStore } from './store';
import { showErrorToast, showToast } from './toastStore';

export interface OtherBookNoteTarget {
  bookPath: string;
  bookName: string;
  noteId: string;
}

// Two quick presses must not open two books (the second open would race the first's mount).
let otherBookOpenInFlight = false;

/** Resolves true once the book is open and the note is requested in the editor; false when another
 * open is already running, a pending note save failed, or the book could not be opened (an error
 * toast says why, and the current book stays open). */
export async function openNoteInOtherBook(target: OtherBookNoteTarget): Promise<boolean> {
  if (otherBookOpenInFlight) return false;
  otherBookOpenInFlight = true;
  try {
    await awaitAllPendingChecklistTicks();
    if (!(await awaitAllPendingNoteSaves())) {
      // The failed save's editor already kept the typed text for recovery in this book.
      showToast({ kind: 'error', message: `A note could not be saved, so ${target.bookName} was not opened` });
      return false;
    }
    const info = await openBookAtPathWithNotices(target.bookPath);
    const { setBook, openEditor } = useStore.getState();
    setBook(info);
    openEditor(target.noteId, 'read');
    return true;
  } catch (error) {
    showErrorToast(error, `Could not open ${target.bookName}`);
    return false;
  } finally {
    otherBookOpenInFlight = false;
  }
}
