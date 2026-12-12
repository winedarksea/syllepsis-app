// "Open in that book" from an other-books search hit: switch to the hit's book, then open the note.
// The switch is the launcher's own path (openBookAtPathWithNotices + setBook), which gives the new
// book a clean per-book slate; the note opens in Read mode afterwards. Search has no unsaved draft
// of its own, and the editor (the one place a draft lives) is not mounted while Search is shown.

import { openBookAtPathWithNotices } from './openBookAtPath';
import { useStore } from './store';
import { showErrorToast } from './toastStore';

export interface OtherBookNoteTarget {
  bookPath: string;
  bookName: string;
  noteId: string;
}

// Two quick presses must not open two books (the second open would race the first's mount).
let otherBookOpenInFlight = false;

/** Resolves true once the book is open and the note is requested in the editor; false when another
 * open is already running or the book could not be opened (an error toast says why, and the
 * current book stays open). */
export async function openNoteInOtherBook(target: OtherBookNoteTarget): Promise<boolean> {
  if (otherBookOpenInFlight) return false;
  otherBookOpenInFlight = true;
  try {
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
