// A placement the server saved (insert_note_after), applied to the editor's note.

import type { NoteDto, PriorEdge } from '../types';

export interface PersistedPlacement {
  prior: PriorEdge | undefined;
  /** The stored note's `metadata.dates.updated` after the placement write. */
  updated: string;
}

/** Only the placement changes: title, summary and body stay the editor's (its body is the save
 * baseline, and a PIN-locked note's server copy is ciphertext). Applied to the editor's current
 * note, never a copy captured before the pre-placement save. */
export function applyPersistedPlacement(current: NoteDto, placement: PersistedPlacement): NoteDto {
  return {
    ...current,
    prior: placement.prior,
    metadata: {
      ...current.metadata,
      dates: { ...current.metadata.dates, updated: placement.updated },
    },
  };
}
