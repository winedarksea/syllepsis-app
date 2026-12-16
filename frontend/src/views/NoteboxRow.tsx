// One Notebox note on the shared list-row anatomy (styles/list-row.css): the title owns the first
// line (star and badges after it, the date at its end), then the next unchecked item or the
// preview, then the facts worth saying. Every control is a sibling of the open button, never inside
// it: the "More actions" menu beside it, and a footer line holding a task's status and progress, an
// imported source's badge and, where notes to place are listed, the suggested destination, "Keep as
// reference" and "Place in book…". In This import a possible repeat's row stands for the pair: how the
// two wordings relate, the other note, and "Compare pair" in place of those actions (still in the menu). While selecting, the open
// button toggles selection.

import { useId } from 'react';
import { HiddenByCategoryBadge } from '../components/HiddenByCategoryBadge';
import { Icon } from '../components/Icon';
import { ListRowHeadingDate } from '../components/ListRowHeadingDate';
import { ListRowMetaLine } from '../components/ListRowMetaLine';
import { NoteBadge } from '../components/NoteBadge';
import { OverflowMenu } from '../components/OverflowMenu';
import { SourceBadge } from '../components/SourceBadge';
import { shownNoteSourceOf } from '../lib/noteSource';
import { listRowDateFor } from '../lib/listRowDate';
import type { ListSortOrder } from '../lib/listSortOrder';
import { humanize, noteListTitle } from '../lib/utils';
import type { NoteDto, NoteboxBadge, NoteboxBadgesConfig, PossibleRepeat } from '../types';
import type { PlacementSuggestions } from '../types/placement';
import { PossibleRepeatLines } from './import-review/PossibleRepeatLines';
import { NoteboxRowStatusMenu } from './notebox/NoteboxRowStatusMenu';
import { noteboxRowMenuItems, type NoteboxRowActions } from './notebox/noteboxRowActions';
import { NoteboxSuggestionLine } from './notebox/NoteboxSuggestionLine';
import { suggestedDestination } from './notebox/suggestedDestination';
import { noteRowDue, noteRowText } from './notebox/noteRowText';
import { noteAwaitsPlacement, noteBookStandingLabel, noteIsTask, notePlaceableFromNotebox } from './noteboxNoteState';
import { NOTEBOX_CLASSIFICATIONS, noteboxScopeListsNotesAwaitingPlacement, type NoteboxScope } from './noteboxOptions';
import { TaskHandoffLines } from './tasks/TaskHandoffLines';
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
  possibleRepeat?: PossibleRepeat;
  onComparePair: (repeat: PossibleRepeat) => void;
}

/** Evergreen counts opens on this device, which says nothing about the note itself, so no row
 * carries it. Recent lists every note, so an Orphan mark on each one would be noise. The Filters
 * sheet finds both ("Often opened on this device", "No incoming links or category"). */
function badgeShownInScope(badge: NoteboxBadge, scope: NoteboxScope): boolean {
  if (badge === 'Evergreen') return false;
  return badge !== 'Orphan' || scope !== 'recent';
}

export function NoteboxRow({
  note, sortOrder, scope, suggestion, badges, badgeThresholds, selecting, selected, actions,
  possibleRepeat, onComparePair,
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
  // "Not in book" is the default, so only the other standings are worth a word on the row; Details
  // and the placement menu still state it.
  const standing = awaitsPlacement ? null : noteBookStandingLabel(note);
  const due = noteRowDue(note, sortOrder);
  // The status control replaces the "Todo" kind label: it says more (Open, Active, Done…).
  const classificationText = classification.kind === 'note' || (isTask && classification.kind === 'todo')
    ? null
    : NOTEBOX_CLASSIFICATIONS[classification.kind];
  // A locked note cannot be placed by its content, but it can still be kept out of the book.
  const showsKeepAsReference = listsNotesToPlace && awaitsPlacement && !possibleRepeat;
  const showsPlaceButton = showsKeepAsReference && notePlaceableFromNotebox(note);
  const showsSuggestion = showsPlaceButton && suggestedDestination(note, suggestion) !== null;
  const source = shownNoteSourceOf(note);
  const showsFooter = !selecting
    && (isTask || source !== null || showsKeepAsReference || possibleRepeat !== undefined);
  // A task's progress stands beside its status, in the footer, which selecting hides.
  const progressInFooter = isTask && !selecting;
  const hiddenByCategory = Boolean(note.hidden_by_categories?.length);
  const showsFacts = Boolean(
    (selecting && isTask) || (progress && !progressInFooter) || due || lifecycle?.archived || lifecycle?.hidden
    || hiddenByCategory || standing || classificationText || note.type !== 'note' || note.categories.length > 0,
  );
  const statusTextId = `${rowId}-status`;
  const progressTextId = `${rowId}-progress`;
  const describedBy = [
    secondLine ? `${rowId}-preview` : null,
    possibleRepeat ? `${rowId}-repeat` : null,
    progressInFooter ? statusTextId : null,
    progressInFooter && progress ? progressTextId : null,
    showsFacts ? `${rowId}-meta` : null,
    rowDate ? `${rowId}-date` : null,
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
          aria-describedby={describedBy || undefined}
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
            {rowDate && <ListRowHeadingDate id={`${rowId}-date`} date={rowDate} />}
          </span>
          {secondLine && <span className="list-row__preview" id={`${rowId}-preview`}>{secondLine}</span>}
          {possibleRepeat && <PossibleRepeatLines repeat={possibleRepeat} id={`${rowId}-repeat`} />}
          {showsFacts && (
            <ListRowMetaLine id={`${rowId}-meta`} categories={note.categories} date={null}>
              {/* The status control is in the footer, which selecting hides. */}
              {selecting && isTask && <span>{TASK_STATUS_LABELS[note.metadata.status ?? 'none']}</span>}
              {progress && !progressInFooter && <span className="notebox-row__progress">{progress}</span>}
              {due && <time className={due.toActOn ? 'notebox-row__due' : undefined} dateTime={due.iso}>{due.text}</time>}
              {lifecycle?.archived && <span>Archived</span>}
              {lifecycle?.hidden && <span>Private</span>}
              {hiddenByCategory && <span><HiddenByCategoryBadge note={note} /></span>}
              {standing && <span>{standing}</span>}
              {classificationText && <span>{classificationText}</span>}
              {note.type !== 'note' && <span>{humanize(note.type)}</span>}
            </ListRowMetaLine>
          )}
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
          {isTask && progress && (
            <span className="notebox-row__progress" id={progressTextId}>{progress}</span>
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
          {(possibleRepeat || showsKeepAsReference) && (
            <span className="notebox-row__actions">
              {possibleRepeat && (
                <button
                  type="button"
                  className="btn btn--sm notebox-row__compare"
                  aria-label={`Compare pair: ${title}`}
                  onClick={() => onComparePair(possibleRepeat)}
                >
                  Compare pair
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
      {!selecting && isTask && (
        <TaskHandoffLines
          taskTitle={title}
          status={note.metadata.status}
          handoff={note.metadata.handoff?.handed_off_to?.at(-1)}
          continues={note.metadata.handoff?.continues}
          onOpenNote={actions.openNote}
        />
      )}
    </li>
  );
}
