// Placement suggestions for the Notebox cards on screen: one batched command call per newly
// visible page, cached by note id. Notes changing (saved, edited elsewhere, newly embedded) make
// the cache stale, so the visible cards are refetched, throttled; a failed page is retried.

import { useCallback, useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { placementApi } from '../lib/placementApi';
import { useNoteEmbedded } from '../lib/useNoteEmbedded';
import { useNotesChangedExternally } from '../lib/useNotesChangedExternally';
import type { NoteDto } from '../types';
import type { PlacementSuggestions } from '../types/placement';

/** Mirrors syllepsis_tauri::commands::llm::queued_jobs::NOTE_UPDATED_EVENT. */
const NOTE_UPDATED_EVENT = 'note-updated';
/** Embedding a batch sends one event per note: refetch at most this often. */
export const PLACEMENT_SUGGESTION_REFRESH_THROTTLE_MS = 5_000;
/** Most ids per call: within the server's `placement.suggestion_batch_note_limit` (100 by
 * default), and one Notebox page, so a refetch of many visible cards is split into pages. */
export const PLACEMENT_SUGGESTION_REQUEST_PAGE_SIZE = 30;
/** One automatic retry after a failed page; later failures wait for the next page or change. */
export const PLACEMENT_SUGGESTION_RETRY_DELAY_MS = 3_000;

/** Unsorted, readable notes are the only ones worth placing (a locked note has no vector). */
function wantsPlacementSuggestion(note: NoteDto): boolean {
  return !note.sorted && !note.pin_locked;
}

export function usePlacementSuggestions(visibleNotes: NoteDto[]) {
  const [suggestionsByNoteId, setSuggestionsByNoteId] =
    useState<ReadonlyMap<string, PlacementSuggestions>>(() => new Map());
  // Ids asked for in the current generation (answered or in flight): never requested twice.
  const requestedNoteIdsRef = useRef<Set<string>>(new Set());
  // Bumped when the cache goes stale; answers from an older generation are dropped.
  const generationRef = useRef(0);
  // Bumping re-runs the request effect (stale cache, or a retry).
  const [requestRound, setRequestRound] = useState(0);
  const retryUsedRef = useRef(false);
  const timersRef = useRef<Set<ReturnType<typeof setTimeout>>>(new Set());
  const refreshTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const mountedRef = useRef(true);

  const schedule = useCallback((run: () => void, delayMs: number) => {
    const timer = setTimeout(() => {
      timersRef.current.delete(timer);
      if (mountedRef.current) run();
    }, delayMs);
    timersRef.current.add(timer);
    return timer;
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    const timers = timersRef.current;
    return () => {
      mountedRef.current = false;
      timers.forEach(clearTimeout);
      timers.clear();
      refreshTimerRef.current = null;
    };
  }, []);

  const markStale = useCallback(() => {
    if (refreshTimerRef.current !== null) return;
    refreshTimerRef.current = schedule(() => {
      refreshTimerRef.current = null;
      generationRef.current += 1;
      requestedNoteIdsRef.current = new Set();
      setRequestRound((round) => round + 1);
    }, PLACEMENT_SUGGESTION_REFRESH_THROTTLE_MS);
  }, [schedule]);

  useNoteEmbedded(markStale);
  useNotesChangedExternally(markStale);
  useEffect(() => {
    let stopListening: (() => void) | null = null;
    let unmounted = false;
    listen(NOTE_UPDATED_EVENT, () => markStale())
      .then((unlisten) => { if (unmounted) unlisten(); else stopListening = unlisten; })
      // No Tauri runtime (tests, plain browser): nothing to hear from.
      .catch(() => {});
    return () => {
      unmounted = true;
      stopListening?.();
    };
  }, [markStale]);

  useEffect(() => {
    const requestedNoteIds = requestedNoteIdsRef.current;
    const generation = generationRef.current;
    const requestPage = (pageNoteIds: string[]) => {
      pageNoteIds.forEach((id) => requestedNoteIds.add(id));
      placementApi.placementSuggestions(pageNoteIds)
        .then((page) => {
          if (!mountedRef.current || generation !== generationRef.current) return;
          retryUsedRef.current = false;
          setSuggestionsByNoteId((previous) => {
            const next = new Map(previous);
            page.forEach((entry) => next.set(entry.note_id, entry));
            return next;
          });
        })
        .catch(() => {
          if (generation !== generationRef.current) return;
          // Asked again on the next page or change, and once after a delay.
          pageNoteIds.forEach((id) => requestedNoteIds.delete(id));
          if (retryUsedRef.current) return;
          retryUsedRef.current = true;
          schedule(() => setRequestRound((round) => round + 1), PLACEMENT_SUGGESTION_RETRY_DELAY_MS);
        });
    };
    const unrequestedNoteIds = visibleNotes
      .filter((note) => wantsPlacementSuggestion(note) && !requestedNoteIds.has(note.id))
      .map((note) => note.id);
    for (let start = 0; start < unrequestedNoteIds.length; start += PLACEMENT_SUGGESTION_REQUEST_PAGE_SIZE) {
      requestPage(unrequestedNoteIds.slice(start, start + PLACEMENT_SUGGESTION_REQUEST_PAGE_SIZE));
    }
  }, [visibleNotes, requestRound, schedule]);

  const forgetSuggestion = useCallback((noteId: string) => {
    setSuggestionsByNoteId((previous) => {
      if (!previous.has(noteId)) return previous;
      const next = new Map(previous);
      next.delete(noteId);
      return next;
    });
  }, []);

  return { suggestionsByNoteId, forgetSuggestion };
}
