// "Place in book…" from a Notebox row, with "Place and next": after placing, the dialog opens on
// the next row that still waits for a place, in the order the writer sees, without opening the
// editor. Nothing is written until the dialog's own button is pressed.

import { useCallback, useEffect, useRef } from 'react';
import { noteListTitle } from '../../lib/utils';
import { requestPlaceInBook } from '../../placement';
import type { NoteDto } from '../../types';
import type { PlacementSuggestions } from '../../types/placement';
import { noteAwaitsPlacement, notePlaceableFromNotebox } from '../noteboxNoteState';

/** The first note after `noteId` in `orderedNotes` that the Notebox can place; null at the end. */
export function nextNoteToPlace(orderedNotes: readonly NoteDto[], noteId: string): NoteDto | null {
  const startIndex = orderedNotes.findIndex((note) => note.id === noteId);
  if (startIndex < 0) return null;
  return orderedNotes.slice(startIndex + 1)
    .find((note) => notePlaceableFromNotebox(note) && noteAwaitsPlacement(note)) ?? null;
}

interface NoteboxPlacementFlowOptions {
  orderedNotes: readonly NoteDto[];
  suggestionsByNoteId: ReadonlyMap<string, PlacementSuggestions>;
  onPlaced: (placed: NoteDto) => void;
}

export function useNoteboxPlacementFlow({ orderedNotes, suggestionsByNoteId, onPlaced }: NoteboxPlacementFlowOptions) {
  // The dialog outlives renders; it must chain over the list as it is now, not as it was.
  const latestRef = useRef({ orderedNotes, suggestionsByNoteId, onPlaced });
  useEffect(() => {
    latestRef.current = { orderedNotes, suggestionsByNoteId, onPlaced };
  }, [orderedNotes, suggestionsByNoteId, onPlaced]);

  return useCallback(async (firstNote: NoteDto) => {
    let note: NoteDto | null = firstNote;
    while (note) {
      const following = nextNoteToPlace(latestRef.current.orderedNotes, note.id);
      const outcome = await requestPlaceInBook({
        noteId: note.id,
        noteTitle: noteListTitle(note),
        suggestion: latestRef.current.suggestionsByNoteId.get(note.id),
        offerPlaceAndNext: following !== null,
      });
      if (outcome.kind !== 'placed') return;
      latestRef.current.onPlaced(outcome.result.note);
      note = outcome.andNext ? following : null;
    }
  }, []);
}
