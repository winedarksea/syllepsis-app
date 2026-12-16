// Everything typed or ticked that is still on its way to disk. Anything that replaces the backend's
// open book must wait for it: a write landing after the swap would fail against the new book.

import { awaitAllPendingNoteSaves } from '../editor/serializedSave';
import { awaitAllPendingChecklistTicks } from '../views/tasks/checklistTickQueue';

/** Resolves once no checklist tick or note save is running or queued. False when a note could not
 * be saved (its editor kept the text for recovery), so the caller must stay in this book. Ticks
 * first: the writer can open a note while they wait, and that note's save is then waited on too. */
export async function awaitAllPendingBookWrites(): Promise<boolean> {
  await awaitAllPendingChecklistTicks();
  return awaitAllPendingNoteSaves();
}
