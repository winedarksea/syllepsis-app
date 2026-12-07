// "Suggested: after X · category Y" on a Notebox card, with one-click accept: inserts the note
// after X (moving X's former successors after it), then tags it with Y.

import { useState } from 'react';
import type { KeyboardEvent, MouseEvent } from 'react';
import { placementApi } from '../lib/placementApi';
import { anchorLabel } from '../lib/placementLabels';
import type { NoteDto, PriorKind } from '../types';
import type { PlacementSuggestions } from '../types/placement';

/** The join an accepted suggestion uses; the editor's Position section can change it later. */
const ACCEPTED_PLACEMENT_JOIN: PriorKind = 'new_paragraph';

interface Props {
  noteId: string;
  suggestion: PlacementSuggestions;
  onAccepted: (updated: NoteDto, warnings: string[]) => void;
}

export function PlacementSuggestionLine({ noteId, suggestion, onAccepted }: Props) {
  const [accepting, setAccepting] = useState(false);
  const [acceptError, setAcceptError] = useState<string | null>(null);
  const anchor = suggestion.anchors[0];
  const category = suggestion.category;
  if (!anchor && !category) return null;

  const accept = async (event: MouseEvent) => {
    event.stopPropagation();
    setAccepting(true);
    setAcceptError(null);
    try {
      let updated: NoteDto | null = null;
      let warnings: string[] = [];
      if (anchor) {
        const placed = await placementApi.insertNoteAfter(noteId, anchor.note_id, ACCEPTED_PLACEMENT_JOIN);
        updated = placed.note;
        warnings = placed.warnings;
      }
      // Reads the note from disk, so it already carries the placement above.
      if (category) updated = await placementApi.addNoteCategory(noteId, category.name);
      if (updated) onAccepted(updated, warnings);
    } catch (e) {
      setAcceptError(String(e));
    } finally {
      setAccepting(false);
    }
  };

  const parts = [
    anchor ? `after ${anchorLabel(anchor)}` : null,
    category ? `category ${category.heading}` : null,
  ].filter(Boolean);

  return (
    <div className="uq-card-suggestion">
      <span>Suggested: {parts.join(' · ')}</span>
      <button
        type="button"
        className="uq-card-suggestion-accept"
        disabled={accepting}
        onClick={accept}
        onKeyDown={(e: KeyboardEvent) => e.stopPropagation()}
      >
        Accept
      </button>
      {acceptError && <span className="uq-card-suggestion-note" role="alert">{acceptError}</span>}
    </div>
  );
}
