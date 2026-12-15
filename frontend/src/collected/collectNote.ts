// Collecting from a row: listed at once, then checked. Every place that offers Collect shows only
// notes the writer can see, but not all of them know whether a note may be quoted and linked (the
// Graph shows notes kept out of search, Search can list hidden ones), so one check here covers all.

import { useStore } from '../lib/store';
import { showToast } from '../lib/toastStore';
import {
  addCollectedEntry, collectedEntryKey, removeCollectedEntries, useCollectedNotesStore, type CollectRequest,
} from './collectedNotesStore';
import { loadCollectedNote } from './loadCollectedNotes';

export const NOTE_NOT_COLLECTED_MESSAGE =
  'Not collected. Notes that are locked, hidden, kept out of search or in Trash can’t be collected.';

/** Collects the note or passage, or takes it off the list when it is there already. */
export function toggleCollected(request: CollectRequest): void {
  const key = collectedEntryKey(request.noteId, request.passage);
  if (useCollectedNotesStore.getState().entries.some((entry) => entry.key === key)) {
    removeCollectedEntries([key]);
    return;
  }
  void collect(request);
}

async function collect(request: CollectRequest): Promise<void> {
  const entry = addCollectedEntry(request);
  const load = await loadCollectedNote(entry, useStore.getState().categories);
  // A failed read leaves it listed: the panel checks again and leaves it out until it can be read.
  if (load.status !== 'withheld' || !useCollectedNotesStore.getState().entries.includes(entry)) return;
  removeCollectedEntries([entry.key]);
  showToast({ kind: 'info', message: NOTE_NOT_COLLECTED_MESSAGE });
}
