// A placement or removal the server saved (place_note / remove_note_from_book), applied to the
// editor's note.

import type { NoteDto } from '../types';

export interface PersistedPlacement {
  prior: NoteDto['prior'];
  /** place_note can add a category (the dialog's "Also add category"). */
  categories: NoteDto['categories'];
  sorted: NoteDto['sorted'];
  /** The stored note's `metadata.dates.updated` after the placement write. */
  updated: string;
}

/** The placement fields of a note as the server saved it. */
export function persistedPlacementOf(savedNote: NoteDto): PersistedPlacement {
  return {
    prior: savedNote.prior,
    categories: savedNote.categories,
    sorted: savedNote.sorted,
    updated: savedNote.metadata.dates.updated,
  };
}

/** Only the placement changes: title, summary and body stay the editor's (its body is the save
 * baseline, text typed meanwhile must survive, and a PIN-locked note's server copy is
 * ciphertext). Applied to the editor's current note, never a copy captured before the
 * pre-placement save. */
export function applyPersistedPlacement(current: NoteDto, placement: PersistedPlacement): NoteDto {
  return {
    ...current,
    prior: placement.prior,
    categories: placement.categories,
    sorted: placement.sorted,
    metadata: {
      ...current.metadata,
      dates: { ...current.metadata.dates, updated: placement.updated },
    },
  };
}
