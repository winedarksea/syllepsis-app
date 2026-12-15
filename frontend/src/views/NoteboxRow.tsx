// One Notebox note on the shared list-row anatomy (styles/list-row.css): the title owns the first
// line (star and badges after it), then the preview, then one meta line with the date last. Every
// control is a sibling of the open button, never inside it: the "More actions" menu beside it, and
// an untinted footer line holding a task's status, an imported source's badge, the suggested
// destination (only when there is one) and, in To place, "Place in book…". While selecting, the
// open button toggles selection.

import { useId } from 'react';
import { HiddenByCategoryBadge } from '../components/HiddenByCategoryBadge';
import { Icon } from '../components/Icon';
import { NoteBadge } from '../components/NoteBadge';
import { OverflowMenu } from '../components/OverflowMenu';
import { SourceBadge } from '../components/SourceBadge';
import { shownNoteSourceOf } from '../lib/noteSource';
import { formatDateTime } from '../lib/formatDate';
import { listRowDateFor } from '../lib/listRowDate';
import type { ListSortOrder } from '../lib/listSortOrder';
import { derivePreviewText, humanize, noteListTitle } from '../lib/utils';
import type { NoteDto, NoteboxBadge, NoteboxBadgesConfig } from '../types';
import type { PlacementSuggestions } from '../types/placement';
import { NoteboxRowStatusMenu } from './notebox/NoteboxRowStatusMenu';
import { noteboxRowMenuItems, type NoteboxRowActions } from './notebox/noteboxRowActions';
import { NoteboxSuggestionLine } from './notebox/NoteboxSuggestionLine';
import { suggestedDestination } from './notebox/suggestedDestination';
import { noteAwaitsPlacement, noteIsTask, notePlaceableFromNotebox, taskIsFinished } from './noteboxNoteState';
import { NOTEBOX_CLASSIFICATIONS, noteboxScopeListsNotesAwaitingPlacement, type NoteboxScope } from './noteboxOptions';
import './notebox/NoteboxRow.css';

const ROW_ICON_SIZE_PX = 16;
const ROW_MENU_ICON_SIZE_PX = 20;
const LOCKED_NOTE_PREVIEW = 'Locked · enter PIN to view';

interface NoteboxRowProps {
  note: NoteDto;
  /** The list's sort order; the row shows the date it sorts by. */
  sortOrder: ListSortOrder;
  scope: NoteboxScope;
  suggestion?: PlacementSuggestions;
  /** Undefined until fetched (or while badges are off). */
  badges?: readonly NoteboxBadge[];
  badgeThresholds?: NoteboxBadgesConfig | null;
  /** Multi-select is on: the row toggles selection instead of opening. */
  selecting: boolean;
  selected: boolean;
  actions: NoteboxRowActions;
  /** Set for an imported note whose wording another note largely holds. */
  onCompareWithMatch?: (note: NoteDto) => void;
}

/** Where the note stands, for the meta line; To place needs no "Not in book" on every row. */
function bookStandingText(note: NoteDto, scope: NoteboxScope): string | null {
  // Being in the book outranks a reference flag a placed note may still carry from an older build.
  if (note.sorted) return 'In book';
  if (note.metadata.lifecycle?.reference_only) return 'Reference';
  if (noteboxScopeListsNotesAwaitingPlacement(scope)) return null;
  return 'Not in book';
}

/** Recent lists every note, so an Orphan mark on each one would be noise; the Filters sheet's
 * "No incoming links or category" option finds them instead. */
function badgeShownInScope(badge: NoteboxBadge, scope: NoteboxScope): boolean {
  return badge !== 'Orphan' || scope !== 'recent';
}

function dueDateText(note: NoteDto): string | null {
  const dueDate = note.metadata.dates.due?.date;
  if (!dueDate || taskIsFinished(note)) return null;
  return `Due ${formatDateTime(dueDate, 'monthDay')}`;
}

export function NoteboxRow({
  note, sortOrder, scope, suggestion, badges, badgeThresholds, selecting, selected, actions,
  onCompareWithMatch,
}: NoteboxRowProps) {
  const rowId = useId();
  const classification = note.metadata.classification;
  const lifecycle = note.metadata.lifecycle;
  const title = noteListTitle(note);
  const preview = note.pin_locked ? LOCKED_NOTE_PREVIEW : derivePreviewText(note.title, note.summary, note.body);
  const rowDate = listRowDateFor(note, sortOrder);
  const shownBadges = badgeThresholds && badges?.length ? badges.filter((badge) => badgeShownInScope(badge, scope)) : [];
  const isTask = noteIsTask(note);
  const standing = bookStandingText(note, scope);
  const dueText = isTask ? dueDateText(note) : null;
  // The status control replaces the "Todo" kind label: it says more (Open, Active, Done…).
  const classificationText = classification.kind === 'note' || (isTask && classification.kind === 'todo')
    ? null
    : NOTEBOX_CLASSIFICATIONS[classification.kind];
  const placeable = notePlaceableFromNotebox(note) && noteAwaitsPlacement(note);
  const showsSuggestion = placeable && suggestedDestination(note, suggestion) !== null;
  const showsPlaceButton = placeable && noteboxScopeListsNotesAwaitingPlacement(scope);
  const source = shownNoteSourceOf(note);
  const showsFooter = !selecting && (isTask || source !== null || showsSuggestion || showsPlaceButton || onCompareWithMatch !== undefined);
  const statusTextId = `${rowId}-status`;
  const describedBy = [
    `${rowId}-meta`, preview ? `${rowId}-preview` : null, isTask && !selecting ? statusTextId : null,
  ].filter(Boolean).join(' ');

  return (
    <li className={`list-row notebox-row${selected ? ' notebox-row--selected' : ''}`}>
      <div className="notebox-row__main">
        <button
          type="button"
          className="list-row__body selectable"
          onClick={() => (selecting ? actions.toggleSelected(note.id) : actions.openNote(note.id))}
          aria-pressed={selecting ? selected : undefined}
          aria-labelledby={`${rowId}-title`}
          aria-describedby={describedBy}
        >
          <span className="list-row__heading">
            {selecting && (
              <Icon
                name={selected ? 'check_box' : 'check_box_outline_blank'}
                size={ROW_MENU_ICON_SIZE_PX}
                fill={selected}
                className="notebox-row__check"
              />
            )}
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
            {standing && <span>{standing}</span>}
            {dueText && <span className="notebox-row__due">{dueText}</span>}
            {lifecycle?.archived && <span>Archived</span>}
            {lifecycle?.hidden && <span>Private</span>}
            {Boolean(note.hidden_by_categories?.length) && <HiddenByCategoryBadge note={note} />}
            {classificationText && <span>{classificationText}</span>}
            {note.type !== 'note' && <span>{humanize(note.type)}</span>}
            {note.categories.length > 0 && (
              <span>{note.categories.map((category) => `#${category}`).join(' ')}</span>
            )}
            {rowDate && <time className="list-row__date" dateTime={rowDate.iso}>{rowDate.text}</time>}
          </span>
        </button>
        {!selecting && (
          <OverflowMenu
            items={noteboxRowMenuItems(note, actions)}
            className="notebox-row__menu"
            triggerClassName="btn btn--ghost btn--icon notebox-row__menu-trigger"
            triggerAriaLabel={`More actions for ${title}`}
            triggerContent={<Icon name="more_vert" size={ROW_MENU_ICON_SIZE_PX} />}
            menuAriaLabel={`Actions for ${title}`}
          />
        )}
      </div>
      {showsFooter && (
        <div className="notebox-row__footer" role="group" aria-label={`Actions for ${title}`}>
          {isTask && (
            <NoteboxRowStatusMenu
              note={note}
              noteTitle={title}
              statusTextId={statusTextId}
              onStatusChanged={actions.adoptRowWrite}
              onFinishedWithFollowUp={actions.adoptFinishedWithFollowUp}
            />
          )}
          {source && <SourceBadge source={source} />}
          {showsSuggestion && (
            <NoteboxSuggestionLine
              note={note}
              noteTitle={title}
              suggestion={suggestion}
              onCategoryAdded={actions.adoptRowWrite}
            />
          )}
          {onCompareWithMatch && (
            <button
              type="button"
              className="btn btn--sm"
              aria-label={`Compare ${title} with the note it repeats`}
              onClick={() => onCompareWithMatch(note)}
            >
              Compare with match
            </button>
          )}
          {showsPlaceButton && (
            <button
              type="button"
              className="btn btn--sm btn--ghost notebox-row__place"
              aria-label={`Place ${title} in book…`}
              onClick={() => actions.placeNote(note)}
            >
              Place in book…
            </button>
          )}
        </div>
      )}
    </li>
  );
}
