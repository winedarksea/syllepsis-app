// Sentences the preview panels show, kept apart from the components (fast-refresh rule).

import type { PlacementNoteRef } from '../types/placement';
import { PLACEMENT_DIALOG_CONFIG } from './placementDialogConfig';

const UNTITLED_NOTE_LABEL = 'Untitled note';

export function placementNoteRefLabel(note: PlacementNoteRef): string {
  return note.title.trim() || UNTITLED_NOTE_LABEL;
}

/** "A will now follow this note" / "A, B and 3 more will now follow this note". */
export function newlyFollowingSentence(notes: readonly PlacementNoteRef[]): string | null {
  if (notes.length === 0) return null;
  const maxNamed = PLACEMENT_DIALOG_CONFIG.newlyFollowingMaxNamedNotes;
  const named = notes.slice(0, maxNamed).map(placementNoteRefLabel);
  const remaining = notes.length - named.length;
  const names = remaining > 0
    ? `${named.join(', ')} and ${remaining} more`
    : named.length > 1 ? `${named.slice(0, -1).join(', ')} and ${named[named.length - 1]}` : named[0];
  return `${names} will now follow this note.`;
}

export const HIDDEN_FROM_BOOK_VIEW_NOTICE =
  'Book View will not show this note (it is hidden, archived or in Trash); the neighbours show where it will sit.';
