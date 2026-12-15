// Placement suggestions for the Notebox rows on screen, only while the list shows notes waiting for
// a place (`wanted`); other scopes neither show nor request them. One batched command call per newly
// visible page, cached by note id. Notes changing (saved, edited elsewhere, newly embedded) make
// the cache stale, so the visible cards are refetched, throttled; a failed page is retried.

import { useCallback, useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { api } from '../lib/api';
import { placementApi } from '../lib/placementApi';
import {
  PLACEMENT_SUGGESTION_REFRESH_THROTTLE_MS, PLACEMENT_SUGGESTION_RETRY_DELAY_MS,
} from '../lib/useSpacedNoteRefresh';
import { useNoteEmbedded } from '../lib/useNoteEmbedded';
import { useNotesChangedExternally } from '../lib/useNotesChangedExternally';
import type { NoteDto } from '../types';
import { noteAwaitsPlacement, notePlaceableFromNotebox } from './noteboxNoteState';
import type { PlacementSuggestions } from '../types/placement';

/** Mirrors syllepsis_tauri::commands::llm::queued_jobs::NOTE_UPDATED_EVENT. */
const NOTE_UPDATED_EVENT = 'note-updated';
/** Most ids per call (one Notebox page), lowered to the book's
 * `placement.suggestion_batch_note_limit`, so a refetch of many visible cards is split into pages
 * the server accepts. */
const PLACEMENT_SUGGESTION_REQUEST_PAGE_SIZE = 30;

/** Readable notes that wait for a place are the only ones worth suggesting for (a locked note has
 * no vector; a reference-only one is not waiting). */
function wantsPlacementSuggestion(note: NoteDto): boolean {
  return notePlaceableFromNotebox(note) && noteAwaitsPlacement(note);
}

export function usePlacementSuggestions(visibleNotes: NoteDto[], wanted: boolean) {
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
  // Null until the book config is read: no request goes out before the server's limit is known.
  const [requestPageSize, setRequestPageSize] = useState<number | null>(null);
  useEffect(() => {
    api.getBookConfig()
      .then((config) => {
        if (!mountedRef.current) return;
        setRequestPageSize(Math.max(1, Math.min(
          PLACEMENT_SUGGESTION_REQUEST_PAGE_SIZE, config.placement.suggestion_batch_note_limit,
        )));
      })
      // Without the config there is no safe page size; the cards simply show no suggestions.
      .catch(() => {});
  }, []);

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
    if (!wanted || requestPageSize === null) return;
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
    for (let start = 0; start < unrequestedNoteIds.length; start += requestPageSize) {
      requestPage(unrequestedNoteIds.slice(start, start + requestPageSize));
    }
  }, [visibleNotes, wanted, requestRound, requestPageSize, schedule]);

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
