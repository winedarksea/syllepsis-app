// Listens for the backend `note-embedded` event, sent after the embedding worker writes a note's
// vectors. Views built on embeddings (related notes) use it to refetch instead of polling.

import { useEffect, useRef } from 'react';
import { listen } from '@tauri-apps/api/event';
import { useStore } from './store';
import type { NoteEmbedded } from '../types';

/** Mirrors syllepsis_tauri::NOTE_EMBEDDED_EVENT. */
export const NOTE_EMBEDDED_EVENT = 'note-embedded';

/** Calls `onEmbedded` for each note embedded in the currently open book. Events for a book that
 * has since been closed are dropped. The latest `onEmbedded` is always used, so callers need not
 * memoize it. */
export function useNoteEmbedded(onEmbedded: (embedded: NoteEmbedded) => void) {
  const openBookPath = useStore((s) => s.book?.path ?? null);
  const onEmbeddedRef = useRef(onEmbedded);
  onEmbeddedRef.current = onEmbedded;
  useEffect(() => {
    if (openBookPath === null) return;
    let stopListening: (() => void) | null = null;
    let unmounted = false;
    listen<NoteEmbedded>(NOTE_EMBEDDED_EVENT, (event) => {
      if (event.payload.book_root === openBookPath) onEmbeddedRef.current(event.payload);
    })
      .then((unlisten) => { if (unmounted) unlisten(); else stopListening = unlisten; })
      // No Tauri runtime (tests, plain browser): there are no embedding jobs to hear from.
      .catch(() => {});
    return () => {
      unmounted = true;
      stopListening?.();
    };
  }, [openBookPath]);
}
