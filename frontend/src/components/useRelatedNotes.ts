// The notes related to one note, by embedding similarity, refetched (spaced) as embeddings and
// saves land. Shared by the related strip under a note and the editor rail's Related section, so
// both show the same list and keep the last good list through a transient error.

import { useEffect, useState } from 'react';
import { api } from '../lib/api';
import { EMBEDDING_VIEW_QUERY_SPACING_MS, useSpacedNoteRefresh } from '../lib/useSpacedNoteRefresh';
import type { RelatedNote } from '../types';
import {
  runNowOrQueued, SECONDARY_LOAD_PRIORITY, type SecondaryLoadQueue,
} from '../editor/useDeferredNoteSecondaryLoads';

interface RelatedState {
  /** The note these notes were fetched for; `loading` stays true until it matches. */
  forNoteId: string | null;
  notes: RelatedNote[];
}

export interface RelatedNotesLoad {
  loading: boolean;
  related: RelatedNote[];
}

/** `secondaryLoadQueue`: the editor's deferred-load queue; `null` waits for it, omitted fetches at once. */
export function useRelatedNotes(noteId: string, secondaryLoadQueue?: SecondaryLoadQueue | null): RelatedNotesLoad {
  const [relatedState, setRelatedState] = useState<RelatedState>({ forNoteId: null, notes: [] });
  const { refreshRevision, recordQueryStarted } = useSpacedNoteRefresh({
    noteId,
    spacingMs: EMBEDDING_VIEW_QUERY_SPACING_MS,
  });

  useEffect(() => {
    if (secondaryLoadQueue === null) return;
    let cancelled = false;
    const fetchRelated = () => api.relatedNotes(noteId)
      .then((notes) => {
        if (!cancelled) setRelatedState({ forNoteId: noteId, notes });
      })
      .catch(() => {
        // A transient error keeps the notes from the last good query. Only a note with nothing
        // loaded yet falls back to an empty list.
        if (!cancelled) {
          setRelatedState((previous) => (
            previous.forNoteId === noteId ? previous : { forNoteId: noteId, notes: [] }
          ));
        }
      });
    const cancelQueuedLoad = runNowOrQueued(secondaryLoadQueue, SECONDARY_LOAD_PRIORITY.relatedNotes, () => {
      recordQueryStarted();
      return fetchRelated();
    });
    return () => {
      cancelled = true;
      cancelQueuedLoad();
    };
  }, [noteId, refreshRevision, recordQueryStarted, secondaryLoadQueue]);

  return { loading: relatedState.forNoteId !== noteId, related: relatedState.notes };
}
