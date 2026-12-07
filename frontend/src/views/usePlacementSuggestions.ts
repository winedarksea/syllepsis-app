// Placement suggestions for the Notebox cards on screen: one batched command call per newly
// visible page, cached by note id for the life of the view.

import { useCallback, useEffect, useRef, useState } from 'react';
import { placementApi } from '../lib/placementApi';
import type { NoteDto } from '../types';
import type { PlacementSuggestions } from '../types/placement';

/** Unsorted, readable notes are the only ones worth placing (a locked note has no vector). */
function wantsPlacementSuggestion(note: NoteDto): boolean {
  return !note.sorted && !note.pin_locked;
}

export function usePlacementSuggestions(visibleNotes: NoteDto[]) {
  const [suggestionsByNoteId, setSuggestionsByNoteId] =
    useState<ReadonlyMap<string, PlacementSuggestions>>(() => new Map());
  // Ids already asked for (answered or in flight), so a page is never requested twice.
  const requestedNoteIdsRef = useRef<Set<string>>(new Set());
  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => { mountedRef.current = false; };
  }, []);

  useEffect(() => {
    const requestedNoteIds = requestedNoteIdsRef.current;
    const pageNoteIds = visibleNotes
      .filter((note) => wantsPlacementSuggestion(note) && !requestedNoteIds.has(note.id))
      .map((note) => note.id);
    if (pageNoteIds.length === 0) return;
    pageNoteIds.forEach((id) => requestedNoteIds.add(id));
    placementApi.placementSuggestions(pageNoteIds)
      .then((page) => {
        if (!mountedRef.current) return;
        setSuggestionsByNoteId((previous) => {
          const next = new Map(previous);
          page.forEach((entry) => next.set(entry.note_id, entry));
          return next;
        });
      })
      // Suggestions are optional: without them the card simply shows none.
      .catch(() => {});
  }, [visibleNotes]);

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
