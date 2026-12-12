// "Place in book" accordion section of MetaPanel: the note's current position as a summary pill
// and buttons that open the Place in book dialog. Nothing here writes: every change to the
// note's place goes through the dialog's explicit commit (place_note / remove_note_from_book),
// which saves the editor draft first and applies the result through `editorSession`.

import { useEffect, useState } from 'react';
import { displayTitle } from '../lib/utils';
import { placementApi } from '../lib/placementApi';
import {
  requestPlaceInBook, type PlaceInBookMode, type PlacementEditorSession, type PlacementSequenceControl,
} from '../placement';
import { SectionHead } from './MetaPanelParts';
import { IN_BOOK_LABEL, NOT_IN_BOOK_LABEL, describeNotePosition } from './notePositionSummary';
import type { Category, NoteDto, NoteTitleEntry } from '../types';
import type { PlacementSuggestions } from '../types/placement';

interface MetaPositionSectionProps {
  note: NoteDto;
  categories: Category[];
  noteTitles: NoteTitleEntry[];
  isOpen: boolean;
  onToggle: () => void;
  editorSession: PlacementEditorSession;
  /** Triage loop: offers "Place and next" and hears the dialog's outcome. */
  placementSequence?: PlacementSequenceControl;
  /** The title as typed in the editor (the saved `note.title` may lag behind it). */
  liveTitle: string;
}

export function MetaPositionSection({
  note, categories, noteTitles, isOpen, onToggle, editorSession, placementSequence, liveTitle,
}: MetaPositionSectionProps) {
  const [suggestion, setSuggestion] = useState<PlacementSuggestions | null>(null);
  // One dialog request at a time from this section; the dialog itself is the only writer.
  const [dialogOpen, setDialogOpen] = useState(false);
  const inBook = Boolean(note.prior);

  // Suggestions pre-fill the dialog. A locked note is outside the search corpus, so it has none.
  const wantsSuggestion = isOpen && !note.pin_locked;
  useEffect(() => {
    if (!wantsSuggestion) return;
    let superseded = false;
    placementApi.placementSuggestions([note.id])
      .then((all) => { if (!superseded) setSuggestion(all[0] ?? null); })
      .catch(() => { if (!superseded) setSuggestion(null); });
    return () => { superseded = true; };
  }, [wantsSuggestion, note.id]);

  const openDialog = (initialMode: PlaceInBookMode) => {
    setDialogOpen(true);
    void requestPlaceInBook({
      noteId: note.id,
      noteTitle: displayTitle(liveTitle, note.summary, note.body),
      initialMode,
      suggestion: suggestion ?? undefined,
      editorSession,
      offerPlaceAndNext: placementSequence?.offerPlaceAndNext,
    })
      .then((outcome) => placementSequence?.onPlacementSettled(outcome))
      .finally(() => setDialogOpen(false));
  };

  return (
    <section className="meta-section">
      <SectionHead
        icon="sort"
        label="Place in book"
        isOpen={isOpen}
        summary={inBook ? IN_BOOK_LABEL : NOT_IN_BOOK_LABEL}
        onToggle={onToggle}
      />
      {isOpen && (
        <div className="dp-section-body">
          <div className="meta-row">
            <span className="dp-summary-pill" data-testid="note-position-summary">
              {describeNotePosition(note, categories, noteTitles)}
            </span>
          </div>
          <div className="meta-row">
            <button
              type="button"
              className="btn btn--sm"
              disabled={dialogOpen}
              onClick={() => openDialog('place')}
            >
              {inBook ? 'Move in book…' : 'Place in book…'}
            </button>
            {inBook && (
              <button
                type="button"
                className="btn btn--ghost btn--sm"
                disabled={dialogOpen}
                onClick={() => openDialog('remove')}
              >
                Remove from book…
              </button>
            )}
          </div>
        </div>
      )}
    </section>
  );
}
