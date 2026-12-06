// Listens for the backend file watcher's `notes-changed-externally` event (another program, or a
// sync pull, changed files in the open book). The app's own saves never send it.

import { useEffect, useRef } from 'react';
import { listen } from '@tauri-apps/api/event';
import { useStore } from './store';
import type { NotesChangedExternally } from '../types';

/** Mirrors syllepsis_tauri::book_watcher::NOTES_CHANGED_EXTERNALLY_EVENT. */
export const NOTES_CHANGED_EXTERNALLY_EVENT = 'notes-changed-externally';

/** Calls `onChange` for each change in the currently open book. Events for a book that has since
 * been closed are dropped. The latest `onChange` is always used, so callers need not memoize it. */
export function useNotesChangedExternally(onChange: (change: NotesChangedExternally) => void) {
  const openBookPath = useStore((s) => s.book?.path ?? null);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;
  useEffect(() => {
    if (openBookPath === null) return;
    let stopListening: (() => void) | null = null;
    let unmounted = false;
    listen<NotesChangedExternally>(NOTES_CHANGED_EXTERNALLY_EVENT, (event) => {
      if (event.payload.book_root === openBookPath) onChangeRef.current(event.payload);
    })
      .then((unlisten) => { if (unmounted) unlisten(); else stopListening = unlisten; })
      // No Tauri runtime (tests, plain browser): there is no watcher to hear from.
      .catch(() => {});
    return () => {
      unmounted = true;
      stopListening?.();
    };
  }, [openBookPath]);
}
