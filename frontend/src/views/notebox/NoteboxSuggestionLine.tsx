// One quiet line under a note that waits for a place in the book, shown only when there is a
// destination to suggest. Only "Add category" writes from here; placing always goes through the
// "Place in book" dialog, which writes nothing until its own button is pressed.
//   suggested anchor:        Suggested: after **Anchor**
//   suggested category only: Suggested: **Category**   [Add category]

import { useState } from 'react';
import { placementApi } from '../../lib/placementApi';
import { anchorLabel } from '../../lib/placementLabels';
import { showErrorToast } from '../../lib/toastStore';
import { displayTitle } from '../../lib/utils';
import type { NoteDto } from '../../types';
import type { PlacementSuggestions } from '../../types/placement';
import { suggestedDestination } from './suggestedDestination';

interface NoteboxSuggestionLineProps {
  note: NoteDto;
  noteTitle: string;
  suggestion: PlacementSuggestions | undefined;
  /** "Add category" tagged the note; it is still not in the book. */
  onCategoryAdded: (tagged: NoteDto) => void;
}

export function NoteboxSuggestionLine({ note, noteTitle, suggestion, onCategoryAdded }: NoteboxSuggestionLineProps) {
  const [addingCategory, setAddingCategory] = useState(false);
  const destination = suggestedDestination(note, suggestion);
  if (!destination) return null;

  if ('anchor' in destination) {
    const { anchor } = destination;
    return (
      <span className="notebox-row__suggestion" title={anchorLabel(anchor)}>
        Suggested: after <strong>{displayTitle(anchor.title, anchor.summary, anchor.body_first_line)}</strong>
      </span>
    );
  }

  const { category } = destination;
  const addSuggestedCategory = async () => {
    setAddingCategory(true);
    try {
      onCategoryAdded(await placementApi.addNoteCategory(note.id, category.name));
    } catch (error) {
      showErrorToast(error, `Could not add category ${category.heading}`);
    } finally {
      setAddingCategory(false);
    }
  };
  return (
    <>
      <span className="notebox-row__suggestion">
        Suggested: <strong>{category.heading}</strong>
      </span>
      <button
        type="button"
        className="btn btn--sm btn--ghost"
        aria-label={`Add category ${category.heading} to ${noteTitle}`}
        disabled={addingCategory}
        onClick={addSuggestedCategory}
      >
        Add category
      </button>
    </>
  );
}
