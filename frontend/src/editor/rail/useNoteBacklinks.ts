// The notes that link to this one, read once per note through the editor's deferred-load queue
// (backlinks scan the whole book, so they wait until the body is on screen).

import { useEffect, useState } from 'react';
import { api } from '../../lib/api';
import { describeError, type DescribedError } from '../../lib/describeError';
import type { NoteBacklink } from '../../types';
import { runNowOrQueued, SECONDARY_LOAD_PRIORITY, type SecondaryLoadQueue } from '../useDeferredNoteSecondaryLoads';

export type NoteBacklinksLoad =
  | { status: 'loading' }
  | { status: 'loaded'; backlinks: NoteBacklink[] }
  | { status: 'failed'; error: DescribedError };

interface BacklinksState {
  forNoteId: string | null;
  load: NoteBacklinksLoad;
}

/** `secondaryLoadQueue`: `null` waits for the queue, omitted fetches at once. */
export function useNoteBacklinks(noteId: string, secondaryLoadQueue?: SecondaryLoadQueue | null): NoteBacklinksLoad {
  const [state, setState] = useState<BacklinksState>({ forNoteId: null, load: { status: 'loading' } });

  useEffect(() => {
    if (secondaryLoadQueue === null) return;
    let cancelled = false;
    const cancelQueuedLoad = runNowOrQueued(secondaryLoadQueue, SECONDARY_LOAD_PRIORITY.noteBacklinks, () => api.noteBacklinks(noteId)
      .then((backlinks) => {
        if (!cancelled) setState({ forNoteId: noteId, load: { status: 'loaded', backlinks } });
      })
      .catch((error) => {
        if (!cancelled) setState({ forNoteId: noteId, load: { status: 'failed', error: describeError(error) } });
      }));
    return () => {
      cancelled = true;
      cancelQueuedLoad();
    };
  }, [noteId, secondaryLoadQueue]);

  return state.forNoteId === noteId ? state.load : { status: 'loading' };
}
