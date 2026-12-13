// Which import Notebox ▸ This import shows, per book, in localStorage (a batch id is a ulid, not
// note text). A missing or vanished id falls back to the import to resume (importBatchShown).

import type { BookInfo } from '../../types';
import { browserStorage } from '../../lib/browserStorage';

const NOTEBOX_IMPORT_BATCH_KEY_PREFIX = 'syllepsis.noteboxImportBatch';

export function noteboxImportBatchStorageKey(bookPath: string): string {
  return `${NOTEBOX_IMPORT_BATCH_KEY_PREFIX}.${bookPath}`;
}

export function readNoteboxImportBatchPreference(book: Pick<BookInfo, 'path'> | null): string | null {
  if (!book) return null;
  try {
    return browserStorage()?.getItem(noteboxImportBatchStorageKey(book.path)) || null;
  } catch {
    return null;
  }
}

/** Best effort: a full or blocked storage only means the choice is not remembered next time. */
export function writeNoteboxImportBatchPreference(book: Pick<BookInfo, 'path'> | null, batchId: string): void {
  if (!book) return;
  try {
    browserStorage()?.setItem(noteboxImportBatchStorageKey(book.path), batchId);
  } catch {
    // Not remembered; the list itself is unaffected.
  }
}
