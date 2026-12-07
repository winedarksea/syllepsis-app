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
  /** The note was placed and/or tagged. `notices` are successor warnings and a failed tagging
   * after a successful placement (the card leaves the Unsorted list, so the queue shows them). */
  onAccepted: (updated: NoteDto, notices: string[]) => void;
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
      if (!anchor) {
        onAccepted(await placementApi.addNoteCategory(noteId, category!.name), []);
        return;
      }
      const placed = await placementApi.insertNoteAfter(
        noteId, anchor.note_id, ACCEPTED_PLACEMENT_JOIN, true,
      );
      if (!category) {
        onAccepted(placed.note, placed.warnings);
        return;
      }
      // The placement is saved whatever happens next, so it is always reported.
      try {
        // Reads the note from disk, so it already carries the placement above.
        onAccepted(await placementApi.addNoteCategory(noteId, category.name), placed.warnings);
      } catch (e) {
        onAccepted(placed.note, [
          ...placed.warnings,
          `Placed, but #${category.name} could not be added: ${String(e)}`,
        ]);
      }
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
