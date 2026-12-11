// Orphan/Dusty/Evergreen badges for the Notebox cards on screen: one batched `notebox_badges`
// call per newly visible page, cached by note id for the life of the view. The view remounts on
// every return from the editor, so badges an open just changed (Evergreen, Dusty) are refetched
// then; an external change (sync pull, another program) refetches the visible cards, throttled.

import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../lib/api';
import { noteboxBadgesApi } from '../lib/noteboxBadgesApi';
import { NOTEBOX_BADGE_REFRESH_THROTTLE_MS } from '../lib/useSpacedNoteRefresh';
import { useNotesChangedExternally } from '../lib/useNotesChangedExternally';
import type { NoteDto, NoteboxBadge, NoteboxBadgesConfig } from '../types';

/** Most ids per call: one Notebox reveal window. */
const NOTEBOX_BADGE_REQUEST_PAGE_SIZE = 30;

export function useNoteboxBadges(visibleNotes: NoteDto[]) {
  const [badgesByNoteId, setBadgesByNoteId] =
    useState<ReadonlyMap<string, readonly NoteboxBadge[]>>(() => new Map());
  // Null until the book config is read; nothing is requested while badges are off or unknown.
  const [badgeConfig, setBadgeConfig] = useState<NoteboxBadgesConfig | null>(null);
  // Ids asked for in the current generation (answered or in flight): never requested twice.
  const requestedNoteIdsRef = useRef<Set<string>>(new Set());
  // Bumped when the cache goes stale; answers from an older generation are dropped.
  const generationRef = useRef(0);
  const [requestRound, setRequestRound] = useState(0);
  const refreshTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    api.getBookConfig()
      .then((config) => { if (mountedRef.current) setBadgeConfig(config.notebox_badges); })
      // Without the config there are no thresholds to explain; the cards simply show no badges.
      .catch(() => {});
    return () => {
      mountedRef.current = false;
      if (refreshTimerRef.current !== null) clearTimeout(refreshTimerRef.current);
      refreshTimerRef.current = null;
    };
  }, []);

  const markStale = useCallback(() => {
    if (refreshTimerRef.current !== null) return;
    refreshTimerRef.current = setTimeout(() => {
      refreshTimerRef.current = null;
      if (!mountedRef.current) return;
      generationRef.current += 1;
      requestedNoteIdsRef.current = new Set();
      setRequestRound((round) => round + 1);
    }, NOTEBOX_BADGE_REFRESH_THROTTLE_MS);
  }, []);
  useNotesChangedExternally(markStale);

  useEffect(() => {
    if (!badgeConfig?.enabled) return;
    const requestedNoteIds = requestedNoteIdsRef.current;
    const generation = generationRef.current;
    const unrequestedNoteIds = visibleNotes
      .map((note) => note.id)
      .filter((noteId) => !requestedNoteIds.has(noteId));
    for (let start = 0; start < unrequestedNoteIds.length; start += NOTEBOX_BADGE_REQUEST_PAGE_SIZE) {
      const pageNoteIds = unrequestedNoteIds.slice(start, start + NOTEBOX_BADGE_REQUEST_PAGE_SIZE);
      pageNoteIds.forEach((noteId) => requestedNoteIds.add(noteId));
      noteboxBadgesApi.noteboxBadges(pageNoteIds)
        .then((page) => {
          if (!mountedRef.current || generation !== generationRef.current) return;
          setBadgesByNoteId((previous) => {
            const next = new Map(previous);
            pageNoteIds.forEach((noteId) => next.set(noteId, page[noteId] ?? []));
            return next;
          });
        })
        .catch(() => {
          // Badges are a hint: asked again when the page next comes into view or goes stale.
          if (generation === generationRef.current) pageNoteIds.forEach((noteId) => requestedNoteIds.delete(noteId));
        });
    }
  }, [visibleNotes, requestRound, badgeConfig]);

  return { badgesByNoteId, badgeConfig };
}
