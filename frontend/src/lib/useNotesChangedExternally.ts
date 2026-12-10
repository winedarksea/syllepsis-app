// Listens for the backend file watcher's `notes-changed-externally` event (another program, or a
// sync pull, changed files in the open book). The app's own saves never send it.

import { useBookEvent } from './useBackendEvent';
import type { NotesChangedExternally } from '../types';

/** Mirrors syllepsis_tauri::book_watcher::NOTES_CHANGED_EXTERNALLY_EVENT. */
export const NOTES_CHANGED_EXTERNALLY_EVENT = 'notes-changed-externally';

/** Calls `onChange` for each change in the currently open book. */
export function useNotesChangedExternally(onChange: (change: NotesChangedExternally) => void) {
  useBookEvent(NOTES_CHANGED_EXTERNALLY_EVENT, onChange);
}
