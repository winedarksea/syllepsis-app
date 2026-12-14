// The property strip's book position: "Place…" for a note outside the book, otherwise a menu
// titled by where it sits ("In book · after Kitchen") with Move and Remove. Nothing here writes:
// every change goes through the Place in book dialog's explicit commit (see usePlaceInBookDialog).

import { Icon } from '../components/Icon';
import { OverflowMenu } from '../components/OverflowMenu';
import type { PlacementEditorSession, PlacementSequenceControl } from '../placement';
import { describeNotePosition } from './notePositionSummary';
import {
  MOVE_IN_BOOK_LABEL, PLACE_IN_BOOK_LABEL, PLACE_IN_BOOK_SHORT_LABEL, REMOVE_FROM_BOOK_LABEL,
} from './notePropertyStripModel';
import { usePlaceInBookDialog } from './usePlaceInBookDialog';
import { usePriorNoteTitle } from './usePriorNoteTitle';
import type { Category, NoteDto } from '../types';

const POSITION_ICON_SIZE = 16;

export interface NotePositionControlProps {
  note: NoteDto;
  categories: Category[];
  editorSession: PlacementEditorSession;
  placementSequence?: PlacementSequenceControl;
  liveTitle: string;
  /** "Place in book…" rather than the strip's short "Place…" (phone Details has the room). */
  fullPlaceLabel?: boolean;
}

export function NotePositionControl({
  note, categories, editorSession, placementSequence, liveTitle, fullPlaceLabel = false,
}: NotePositionControlProps) {
  const inBook = Boolean(note.prior);
  const { dialogOpen, openPlaceInBookDialog } = usePlaceInBookDialog({
    note, liveTitle, editorSession, placementSequence,
  });
  const priorNoteTitle = usePriorNoteTitle(note);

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
          {fullPlaceLabel ? PLACE_IN_BOOK_LABEL : PLACE_IN_BOOK_SHORT_LABEL}
        </span>
      </button>
    );
  }

  const positionDescription = describeNotePosition(note, categories, priorNoteTitle);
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
