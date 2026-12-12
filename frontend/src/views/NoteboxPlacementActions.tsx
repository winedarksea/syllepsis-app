// The tinted strip under a not-in-book Notebox row. Each button says what it does, and only
// "Add category" writes from here; placing always goes through the "Place in book" dialog, which
// writes nothing until its own button is pressed.
//   suggested anchor:        After **Anchor**         [Place in book…]   (dialog pre-filled)
//   suggested category only: **Category**   [Add category]   [Place in book…]
//   no suggestion:                                            [Place in book…]

import { useState } from 'react';
import { placementApi } from '../lib/placementApi';
import { anchorLabel } from '../lib/placementLabels';
import { showErrorToast } from '../lib/toastStore';
import { displayTitle, noteListTitle } from '../lib/utils';
import { requestPlaceInBook } from '../placement';
import type { NoteDto } from '../types';
import type { PlacementSuggestions } from '../types/placement';

interface NoteboxPlacementActionsProps {
  note: NoteDto;
  suggestion?: PlacementSuggestions;
  /** The dialog placed the note; `placed` is the note as saved. */
  onPlaced: (placed: NoteDto) => void;
  /** "Add category" tagged the note; it is still not in the book. */
  onCategoryAdded: (tagged: NoteDto) => void;
}

export function NoteboxPlacementActions({ note, suggestion, onPlaced, onCategoryAdded }: NoteboxPlacementActionsProps) {
  const [addingCategory, setAddingCategory] = useState(false);
  const noteTitle = noteListTitle(note);
  const anchor = suggestion?.anchors[0];
  const suggestedCategory = suggestion?.category && !note.categories.includes(suggestion.category.name)
    ? suggestion.category
    : null;

  const openPlaceInBook = async () => {
    const outcome = await requestPlaceInBook({ noteId: note.id, noteTitle, suggestion });
    if (outcome.kind === 'placed') onPlaced(outcome.result.note);
  };

  const addSuggestedCategory = async () => {
    if (!suggestedCategory) return;
    setAddingCategory(true);
    try {
      onCategoryAdded(await placementApi.addNoteCategory(note.id, suggestedCategory.name));
    } catch (error) {
      showErrorToast(error, `Could not add category ${suggestedCategory.heading}`);
    } finally {
      setAddingCategory(false);
    }
  };

  return (
    <div className="list-row__action-strip" role="group" aria-label={`Place ${noteTitle}`}>
      {anchor ? (
        <>
          <span className="uq-action-strip-label" title={anchorLabel(anchor)}>
            After <strong>{displayTitle(anchor.title, anchor.summary, anchor.body_first_line)}</strong>
          </span>
          <button type="button" className="btn btn--sm btn--ghost" onClick={openPlaceInBook}>Place in book…</button>
        </>
      ) : (
        <>
          {suggestedCategory && (
            <>
              <strong className="uq-action-strip-label">{suggestedCategory.heading}</strong>
              <button
                type="button"
                className="btn btn--sm btn--ghost"
                disabled={addingCategory}
                onClick={addSuggestedCategory}
              >
                Add category
              </button>
            </>
          )}
          <button type="button" className="btn btn--sm btn--ghost" onClick={openPlaceInBook}>Place in book…</button>
        </>
      )}
    </div>
  );
}
