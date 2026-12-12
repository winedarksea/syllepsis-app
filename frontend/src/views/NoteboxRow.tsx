// One Notebox note on the shared list-row anatomy (styles/list-row.css): the title owns the first
// line (star and badges after it), then the preview, then one meta line with the date last. A note
// that is not in the book gets the placement strip directly under its body.

import { useId } from 'react';
import { HiddenByCategoryBadge } from '../components/HiddenByCategoryBadge';
import { Icon } from '../components/Icon';
import { NoteBadge } from '../components/NoteBadge';
import { listRowDateFor } from '../lib/listRowDate';
import type { ListSortOrder } from '../lib/listSortOrder';
import { derivePreviewText, humanize, noteListTitle } from '../lib/utils';
import type { NoteDto, NoteboxBadge, NoteboxBadgesConfig } from '../types';
import type { PlacementSuggestions } from '../types/placement';
import { NOTEBOX_CLASSIFICATIONS } from './noteboxOptions';
import { NoteboxPlacementActions } from './NoteboxPlacementActions';

const ROW_ICON_SIZE_PX = 16;
const LOCKED_NOTE_PREVIEW = 'Locked · enter PIN to view';

interface NoteboxRowProps {
  note: NoteDto;
  /** The list's sort order; the row shows the date it sorts by. */
  sortOrder: ListSortOrder;
  /** "In book / Not in book" on the meta line; redundant in the Not-in-book scope. */
  showBookStatus: boolean;
  suggestion?: PlacementSuggestions;
  /** Undefined until fetched (or while badges are off). */
  badges?: readonly NoteboxBadge[];
  badgeThresholds?: NoteboxBadgesConfig | null;
  onOpen: (noteId: string) => void;
  onPlaced: (placed: NoteDto) => void;
  onCategoryAdded: (tagged: NoteDto) => void;
}

export function NoteboxRow({
  note, sortOrder, showBookStatus, suggestion, badges, badgeThresholds, onOpen, onPlaced, onCategoryAdded,
}: NoteboxRowProps) {
  const rowId = useId();
  const classification = note.metadata.classification;
  const lifecycle = note.metadata.lifecycle;
  const title = noteListTitle(note);
  const preview = note.pin_locked ? LOCKED_NOTE_PREVIEW : derivePreviewText(note.title, note.summary, note.body);
  const rowDate = listRowDateFor(note, sortOrder);
  const shownBadges = badgeThresholds && badges?.length ? badges : [];
  // A locked note has no readable body to place by, and the dialog could not load it.
  const offersPlacement = !note.sorted && !note.pin_locked;

  return (
    <li className="list-row uq-row">
      <button
        type="button"
        className="list-row__body selectable"
        onClick={() => onOpen(note.id)}
        aria-labelledby={`${rowId}-title`}
        aria-describedby={`${rowId}-meta${preview ? ` ${rowId}-preview` : ''}`}
      >
        <span className="list-row__heading">
          <span className="list-row__title" id={`${rowId}-title`}>{title}</span>
          {classification.starred && (
            <span className="uq-row-star"><Icon name="star" size={ROW_ICON_SIZE_PX} fill title="Starred" /></span>
          )}
          {note.pin_locked && <Icon name="lock" size={ROW_ICON_SIZE_PX} title="PIN-locked" />}
          {badgeThresholds && shownBadges.length > 0 && (
            <span className="uq-row-badges">
              {shownBadges.map((badge) => <NoteBadge key={badge} badge={badge} thresholds={badgeThresholds} />)}
            </span>
          )}
        </span>
        {preview && <span className="list-row__preview" id={`${rowId}-preview`}>{preview}</span>}
        <span className="list-row__meta-line" id={`${rowId}-meta`}>
          {showBookStatus && <span>{note.sorted ? 'In book' : 'Not in book'}</span>}
          {lifecycle?.archived && <span>Archived</span>}
          {lifecycle?.hidden && <span>Private</span>}
          {Boolean(note.hidden_by_categories?.length) && <HiddenByCategoryBadge note={note} />}
          {classification.kind !== 'note' && <span>{NOTEBOX_CLASSIFICATIONS[classification.kind]}</span>}
          {note.type !== 'note' && <span>{humanize(note.type)}</span>}
          {note.categories.length > 0 && (
            <span>{note.categories.map((category) => `#${category}`).join(' ')}</span>
          )}
          {rowDate && <time className="list-row__date" dateTime={rowDate.iso}>{rowDate.text}</time>}
        </span>
      </button>
      {offersPlacement && (
        <NoteboxPlacementActions
          note={note}
          suggestion={suggestion}
          onPlaced={onPlaced}
          onCategoryAdded={onCategoryAdded}
        />
      )}
    </li>
  );
}
