// The property strip's book position: "Place…" for a note outside the book, otherwise a menu
// titled by where it sits ("In book · after Kitchen") with Move and Remove. Nothing here writes:
// every change goes through the Place in book dialog's explicit commit (see usePlaceInBookDialog).

import { useEffect } from 'react';
import { Icon } from '../components/Icon';
import { OverflowMenu } from '../components/OverflowMenu';
import type { PlacementEditorSession, PlacementSequenceControl } from '../placement';
import { describeNotePosition } from './notePositionSummary';
import {
  MOVE_IN_BOOK_LABEL, PLACE_IN_BOOK_LABEL, PLACE_IN_BOOK_SHORT_LABEL, REMOVE_FROM_BOOK_LABEL,
} from './notePropertyStripModel';
import { usePlaceInBookDialog } from './usePlaceInBookDialog';
import type { Category, NoteDto, NoteTitleEntry } from '../types';

const POSITION_ICON_SIZE = 16;

export interface NotePositionControlProps {
  note: NoteDto;
  categories: Category[];
  noteTitles: NoteTitleEntry[];
  requestNoteTitles: () => void;
  editorSession: PlacementEditorSession;
  placementSequence?: PlacementSequenceControl;
  liveTitle: string;
}

export function NotePositionControl({
  note, categories, noteTitles, requestNoteTitles, editorSession, placementSequence, liveTitle,
}: NotePositionControlProps) {
  const inBook = Boolean(note.prior);
  const { dialogOpen, openPlaceInBookDialog } = usePlaceInBookDialog({
    note, liveTitle, editorSession, placementSequence,
  });

  // "after <title>" needs the title list. It is read once per editor and only for a placed note,
  // after the note has painted, so opening a note outside the book does not pay for the read.
  useEffect(() => {
    if (inBook) requestNoteTitles();
  }, [inBook, requestNoteTitles]);

  if (!inBook) {
    return (
      <button
        type="button"
        className="btn btn--ghost btn--sm note-property-strip__position"
        disabled={dialogOpen}
        aria-label={PLACE_IN_BOOK_LABEL}
        title={PLACE_IN_BOOK_LABEL}
        onClick={() => openPlaceInBookDialog('place')}
      >
        <Icon name="sort" size={POSITION_ICON_SIZE} />
        <span className="note-property-strip__position-text" data-testid="note-property-strip-position">
          {PLACE_IN_BOOK_SHORT_LABEL}
        </span>
      </button>
    );
  }

  const positionDescription = describeNotePosition(note, categories, noteTitles);
  return (
    <OverflowMenu
      align="start"
      className="note-property-strip__position-menu"
      triggerAriaLabel={`Place in book: ${positionDescription}`}
      triggerTitle={positionDescription}
      triggerClassName="btn btn--ghost btn--sm note-property-strip__position"
      triggerContent={(
        <>
          <Icon name="sort" size={POSITION_ICON_SIZE} />
          <span className="note-property-strip__position-text" data-testid="note-property-strip-position">
            {positionDescription}
          </span>
        </>
      )}
      menuAriaLabel="Place in book"
      items={[
        { key: 'move', label: MOVE_IN_BOOK_LABEL, disabled: dialogOpen, onSelect: () => openPlaceInBookDialog('place') },
        { key: 'remove', label: REMOVE_FROM_BOOK_LABEL, disabled: dialogOpen, onSelect: () => openPlaceInBookDialog('remove') },
      ]}
    />
  );
}
