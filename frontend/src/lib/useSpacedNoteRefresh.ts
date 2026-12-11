// Refetch scheduling for views derived from a note's embeddings and saved text (related notes,
// the overlap banner). Triggers arrive in bursts (a bulk embedding pass, autosaves every few
// seconds) and each refetch runs a full backend query, so queries are spaced at least
// `spacingMs` apart. A trigger inside the window is queued for its end, so the newest state is
// still fetched within one spacing of the last trigger.

import { useCallback, useEffect, useRef, useState } from 'react';
import { useStore } from './store';
import { useNoteEmbedded } from './useNoteEmbedded';
import type { NoteEmbedded } from '../types';

/** Minimum gap between embedding-derived queries (related notes, overlap) for one note. */
export const EMBEDDING_VIEW_QUERY_SPACING_MS = 2000;
/** Notebox placement suggestions: embedding a batch sends one event per note, so the visible
 * cards are refetched at most this often. */
export const PLACEMENT_SUGGESTION_REFRESH_THROTTLE_MS = 5_000;
/** Notebox placement suggestions: one automatic retry after a failed page. */
export const PLACEMENT_SUGGESTION_RETRY_DELAY_MS = 3_000;
/** Notebox badges: an external change (a sync pull may touch many notes) refetches the visible
 * cards at most this often. */
export const NOTEBOX_BADGE_REFRESH_THROTTLE_MS = 5_000;
/** How long the editor waits for the `note-updated` event its own placement causes. */
export const OWN_NOTE_UPDATE_EXPECTATION_MS = 10_000;

interface SpacedNoteRefreshOptions {
  noteId: string;
  spacingMs: number;
  /** Which `note-embedded` events trigger a refresh; all of them when omitted. */
  refreshOnEmbedded?: (embedded: NoteEmbedded) => boolean;
}

interface SpacedNoteRefresh {
  /** Bumped for each refresh that is due; put it in the fetch effect's dependencies. */
  refreshRevision: number;
  /** Call when a query starts, so the spacing window is measured from it. */
  recordQueryStarted: () => void;
}

export function useSpacedNoteRefresh(
  { noteId, spacingMs, refreshOnEmbedded }: SpacedNoteRefreshOptions,
): SpacedNoteRefresh {
  const noteSavedRevision = useStore((s) => s.noteSavedRevision);
  const lastSavedNoteId = useStore((s) => s.lastSavedNoteId);
  const [refreshRevision, setRefreshRevision] = useState(0);
  const lastQueryAtMsRef = useRef(Number.NEGATIVE_INFINITY);
  const pendingRefreshTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const savedRevisionSeenRef = useRef(noteSavedRevision);

  const cancelPendingRefresh = useCallback(() => {
    if (pendingRefreshTimerRef.current === null) return;
    clearTimeout(pendingRefreshTimerRef.current);
    pendingRefreshTimerRef.current = null;
  }, []);

  const requestRefresh = useCallback(() => {
    // A refresh is already queued; it will read the newest embeddings and saved text when it runs.
    if (pendingRefreshTimerRef.current !== null) return;
    const elapsedMs = Date.now() - lastQueryAtMsRef.current;
    if (elapsedMs >= spacingMs) {
      setRefreshRevision((revision) => revision + 1);
      return;
    }
    pendingRefreshTimerRef.current = setTimeout(() => {
      pendingRefreshTimerRef.current = null;
      setRefreshRevision((revision) => revision + 1);
    }, spacingMs - elapsedMs);
  }, [spacingMs]);

  // A queued refresh belongs to the note it was requested for.
  useEffect(() => cancelPendingRefresh, [noteId, cancelPendingRefresh]);

  useNoteEmbedded((embedded) => {
    if (!refreshOnEmbedded || refreshOnEmbedded(embedded)) requestRefresh();
  });

  // Skips the first value: the caller's fetch on mount already covers it. A save for another note
  // is skipped too: after Prev/Next the previous note's last save lands here, and refetching for
  // it would queue a book-wide query right behind the new note's first one.
  useEffect(() => {
    if (savedRevisionSeenRef.current === noteSavedRevision) return;
    savedRevisionSeenRef.current = noteSavedRevision;
    if (lastSavedNoteId !== noteId) return;
    requestRefresh();
  }, [lastSavedNoteId, noteId, noteSavedRevision, requestRefresh]);

  const recordQueryStarted = useCallback(() => {
    lastQueryAtMsRef.current = Date.now();
  }, []);

  return { refreshRevision, recordQueryStarted };
}
