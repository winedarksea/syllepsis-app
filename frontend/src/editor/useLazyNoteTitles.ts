// The editor's list of every note's title, read on first need (`@note` autocomplete, the position
// picker) rather than on every note open: it is a whole-book read, and the old full `list_notes`
// on mount sent every body over IPC on each switch.

import { useCallback, useRef, useState } from 'react';
import { api } from '../lib/api';
import type { NoteTitleEntry } from '../types';

export interface LazyNoteTitles {
  /** Empty until `requestNoteTitles` has been called and the list has arrived. */
  noteTitles: NoteTitleEntry[];
  /** Starts the read once per editor; later calls do nothing. */
  requestNoteTitles: () => void;
}

export function useLazyNoteTitles(): LazyNoteTitles {
  const [noteTitles, setNoteTitles] = useState<NoteTitleEntry[]>([]);
  const requestedRef = useRef(false);
  const requestNoteTitles = useCallback(() => {
    if (requestedRef.current) return;
    requestedRef.current = true;
    api.listNoteTitles()
      .then(setNoteTitles)
      // A failed read may be retried by the next request.
      .catch(() => { requestedRef.current = false; });
  }, []);
  return { noteTitles, requestNoteTitles };
}
