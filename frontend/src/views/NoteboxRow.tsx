// One Notebox note on the shared list-row anatomy (styles/list-row.css): the title owns the first
// line (star and badges after it), then the next unchecked item or the preview, then the facts
// line with the date last. Every control is a sibling of the open button, never inside it: the
// "More actions" menu beside it, and a footer line holding a task's status, an imported source's
// badge and, where notes to place are listed, the suggested destination, "Keep as reference" and
// "Place in book…" (after "Compare…" on a possible repeat). While selecting, the open button toggles selection.

import { useId } from 'react';
import { HiddenByCategoryBadge } from '../components/HiddenByCategoryBadge';
import { Icon } from '../components/Icon';
import { ListRowMetaLine } from '../components/ListRowMetaLine';
import { NoteBadge } from '../components/NoteBadge';
import { OverflowMenu } from '../components/OverflowMenu';
import { SourceBadge } from '../components/SourceBadge';
import { shownNoteSourceOf } from '../lib/noteSource';
import { listRowDateFor } from '../lib/listRowDate';
import type { ListSortOrder } from '../lib/listSortOrder';
import { humanize, noteListTitle } from '../lib/utils';
import type { NoteDto, NoteboxBadge, NoteboxBadgesConfig } from '../types';
import type { PlacementSuggestions } from '../types/placement';
import { NoteboxRowStatusMenu } from './notebox/NoteboxRowStatusMenu';
import { noteboxRowMenuItems, type NoteboxRowActions } from './notebox/noteboxRowActions';
import { NoteboxSuggestionLine } from './notebox/NoteboxSuggestionLine';
import { suggestedDestination } from './notebox/suggestedDestination';
import { noteRowDue, noteRowText } from './notebox/noteRowText';
import { noteAwaitsPlacement, noteBookStandingLabel, noteIsTask, notePlaceableFromNotebox } from './noteboxNoteState';
import { NOTEBOX_CLASSIFICATIONS, noteboxScopeListsNotesAwaitingPlacement, type NoteboxScope } from './noteboxOptions';
import { TASK_STATUS_LABELS } from './tasks/taskModel';
import './notebox/NoteboxRow.css';

const ROW_ICON_SIZE_PX = 16;
const ROW_MENU_ICON_SIZE_PX = 20;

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

/** Recent lists every note, so an Orphan mark on each one would be noise; the Filters sheet's
 * "No incoming links or category" option finds them instead. */
function badgeShownInScope(badge: NoteboxBadge, scope: NoteboxScope): boolean {
  return badge !== 'Orphan' || scope !== 'recent';
}

export function NoteboxRow({
  note, sortOrder, scope, suggestion, badges, badgeThresholds, selecting, selected, actions,
  onCompareWithMatch,
}: NoteboxRowProps) {
  const rowId = useId();
  const classification = note.metadata.classification;
  const lifecycle = note.metadata.lifecycle;
  const title = noteListTitle(note);
  const { secondLine, progress } = noteRowText(note);
  // Sorted by due date, the due fact is the row's date.
  const rowDate = sortOrder.field === 'due' ? null : listRowDateFor(note, sortOrder);
  const shownBadges = badgeThresholds && badges?.length ? badges.filter((badge) => badgeShownInScope(badge, scope)) : [];
  const isTask = noteIsTask(note);
  const awaitsPlacement = noteAwaitsPlacement(note);
  const listsNotesToPlace = noteboxScopeListsNotesAwaitingPlacement(scope);
  // Every row of To place waits for a place, so it does not say "Not in book" on each one.
  const standing = awaitsPlacement && listsNotesToPlace ? null : noteBookStandingLabel(note);
  const due = noteRowDue(note, sortOrder);
  // The status control replaces the "Todo" kind label: it says more (Open, Active, Done…).
  const classificationText = classification.kind === 'note' || (isTask && classification.kind === 'todo')
    ? null
    : NOTEBOX_CLASSIFICATIONS[classification.kind];
  // A locked note cannot be placed by its content, but it can still be kept out of the book.
  const showsKeepAsReference = listsNotesToPlace && awaitsPlacement;
  const showsPlaceButton = showsKeepAsReference && notePlaceableFromNotebox(note);
  const showsSuggestion = showsPlaceButton && suggestedDestination(note, suggestion) !== null;
  const source = shownNoteSourceOf(note);
  const showsFooter = !selecting
    && (isTask || source !== null || showsKeepAsReference || onCompareWithMatch !== undefined);
  const statusTextId = `${rowId}-status`;
  const describedBy = [
    `${rowId}-meta`, secondLine ? `${rowId}-preview` : null, isTask && !selecting ? statusTextId : null,
  ].filter(Boolean).join(' ');

  return (
    <li
      className={`list-row notebox-row${selected ? ' notebox-row--selected' : ''}`}
      data-notebox-note-id={note.id}
    >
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
          {secondLine && <span className="list-row__preview" id={`${rowId}-preview`}>{secondLine}</span>}
          <ListRowMetaLine id={`${rowId}-meta`} categories={note.categories} date={rowDate}>
            {/* The status control is in the footer, which selecting hides. */}
            {selecting && isTask && <span>{TASK_STATUS_LABELS[note.metadata.status ?? 'none']}</span>}
            {progress && <span className="notebox-row__progress">{progress}</span>}
            {due && <time className={due.toActOn ? 'notebox-row__due' : undefined} dateTime={due.iso}>{due.text}</time>}
            {standing && <span>{standing}</span>}
            {lifecycle?.archived && <span>Archived</span>}
            {lifecycle?.hidden && <span>Private</span>}
            {Boolean(note.hidden_by_categories?.length) && <span><HiddenByCategoryBadge note={note} /></span>}
            {classificationText && <span>{classificationText}</span>}
            {note.type !== 'note' && <span>{humanize(note.type)}</span>}
          </ListRowMetaLine>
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
          {(onCompareWithMatch || showsKeepAsReference) && (
            <span className="notebox-row__actions">
              {onCompareWithMatch && (
                <button
                  type="button"
                  className="btn btn--sm notebox-row__compare"
                  aria-label={`Compare ${title} with the note it repeats`}
                  onClick={() => onCompareWithMatch(note)}
                >
                  Compare…
                </button>
              )}
              {showsKeepAsReference && (
                <button
                  type="button"
                  className="btn btn--sm btn--ghost notebox-row__keep-as-reference"
                  aria-label={`Keep as reference: ${title}`}
                  onClick={() => actions.setReferenceOnly(note, true)}
                >
                  Keep as reference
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
            </span>
          )}
        </div>
      )}
    </li>
  );
}
