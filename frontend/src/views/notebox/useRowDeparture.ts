// What happens around a row leaving the Notebox list under the writer's hand (kept as reference,
// placed, trashed). The rows below move up, so for a moment a second click of a double-click would
// act on a different note: clicks in the list are dropped until that moment has passed. And focus
// would fall to <body>: a keyboard user is put on the next row's matching control instead.

import {
  useCallback, useEffect, useLayoutEffect, useRef, type FocusEvent, type KeyboardEvent, type MouseEvent, type RefObject,
} from 'react';
import type { NoteDto } from '../../types';

/** The longest double-click interval of the common systems. */
export const ROW_SHIFT_CLICK_GUARD_MS = 500;
/** NoteboxRow puts it on each row's list item. */
const NOTEBOX_ROW_NOTE_ID_ATTRIBUTE = 'data-notebox-note-id';
const ROW_OPEN_CONTROL_SELECTOR = '.list-row__body';
const ROW_CONTROL_SELECTORS = [
  '.notebox-row__compare', '.notebox-row__keep-as-reference', '.notebox-row__place', '.notebox-row__menu-trigger', '.notebox-row__status-trigger',
  ROW_OPEN_CONTROL_SELECTOR,
];
const LIST_HEADING_SELECTOR = '.page-header-title';
const DIALOG_SELECTOR = '[role="dialog"], [role="alertdialog"]';

interface FocusedRowControl {
  noteId: string;
  controlSelector: string;
}

/** A focused row that left, until focus has somewhere to go. */
interface DepartedRow extends FocusedRowControl {
  noteIdsBefore: readonly string[];
}

function focusIsOnNothing(): boolean {
  return document.activeElement === null || document.activeElement === document.body;
}

function focusedRowControl(target: Element): FocusedRowControl | null {
  const noteId = target.closest(`[${NOTEBOX_ROW_NOTE_ID_ATTRIBUTE}]`)?.getAttribute(NOTEBOX_ROW_NOTE_ID_ATTRIBUTE);
  if (!noteId) return null;
  return {
    noteId,
    controlSelector: ROW_CONTROL_SELECTORS.find((selector) => target.closest(selector)) ?? ROW_OPEN_CONTROL_SELECTOR,
  };
}

/** The nearest note after `noteId` in the old order that is still listed, else the nearest before. */
function remainingNeighbour(
  previousNoteIds: readonly string[], noteId: string, listedNoteIds: ReadonlySet<string>,
): string | null {
  const index = previousNoteIds.indexOf(noteId);
  if (index < 0) return null;
  const isListed = (candidate: string) => listedNoteIds.has(candidate);
  return previousNoteIds.slice(index + 1).find(isListed) ?? previousNoteIds.slice(0, index).findLast(isListed) ?? null;
}

function focusRowOrHeading(view: HTMLElement, noteId: string | null, controlSelector: string) {
  const row = noteId === null ? undefined : [...view.querySelectorAll(`[${NOTEBOX_ROW_NOTE_ID_ATTRIBUTE}]`)]
    .find((listedRow) => listedRow.getAttribute(NOTEBOX_ROW_NOTE_ID_ATTRIBUTE) === noteId);
  // A locked neighbour has no Place button, so its open button stands in.
  const control = row?.querySelector<HTMLElement>(controlSelector) ?? row?.querySelector<HTMLElement>(ROW_OPEN_CONTROL_SELECTOR);
  if (control) {
    control.focus();
    return;
  }
  const heading = view.querySelector<HTMLElement>(LIST_HEADING_SELECTOR);
  if (!heading) return;
  heading.tabIndex = -1;
  heading.focus();
}

/** Whether the writer's latest input was the keyboard (or an assistive-technology click). */
function useLatestInputWasKeyboard(): RefObject<boolean> {
  const latestInputWasKeyboardRef = useRef(false);
  useEffect(() => {
    const onPointerDown = () => { latestInputWasKeyboardRef.current = false; };
    const onKeyDown = () => { latestInputWasKeyboardRef.current = true; };
    // `detail` is 0 for a click no pointer made.
    const onClick = (event: globalThis.MouseEvent) => {
      if (event.detail === 0) latestInputWasKeyboardRef.current = true;
    };
    // Capture: an open dialog stops its key events from travelling on.
    document.addEventListener('pointerdown', onPointerDown, true);
    document.addEventListener('keydown', onKeyDown, true);
    document.addEventListener('click', onClick, true);
    return () => {
      document.removeEventListener('pointerdown', onPointerDown, true);
      document.removeEventListener('keydown', onKeyDown, true);
      document.removeEventListener('click', onClick, true);
    };
  }, []);
  return latestInputWasKeyboardRef;
}

/**
 * `listSetupKey` names the scope, filters and sort: rows that go because those changed did not
 * leave under the writer's hand. Spread `listHandlers` on the element holding the rows.
 */
export function useRowDeparture(
  viewRef: RefObject<HTMLElement | null>, orderedNotes: readonly NoteDto[], listSetupKey: string,
) {
  const latestInputWasKeyboardRef = useLatestInputWasKeyboard();
  const lastFocusedControlRef = useRef<FocusedRowControl | null>(null);
  const rowsShiftedAtRef = useRef(Number.NEGATIVE_INFINITY);
  const previousListRef = useRef<{ listSetupKey: string; noteIds: readonly string[] } | null>(null);

  const departedRowRef = useRef<DepartedRow | null>(null);

  const settleFocusOfDepartedRow = useCallback(() => {
    const departedRow = departedRowRef.current;
    if (!departedRow || !viewRef.current) return;
    // A dialog that outlives the row (Compare closes after its merge) gives focus back to a
    // button that is gone, so wait for it to close.
    if (document.activeElement?.closest(DIALOG_SELECTOR)) return;
    // Focus that moved on by itself, and pointer users, are left alone.
    if (focusIsOnNothing() && latestInputWasKeyboardRef.current) {
      const listedNoteIds = new Set(previousListRef.current?.noteIds);
      focusRowOrHeading(
        viewRef.current,
        remainingNeighbour(departedRow.noteIdsBefore, departedRow.noteId, listedNoteIds),
        departedRow.controlSelector,
      );
      // A closing dialog keeps the page inert until its own cleanup; the next call gets through.
      if (focusIsOnNothing()) return;
    }
    departedRowRef.current = null;
  }, [viewRef, latestInputWasKeyboardRef]);

  // Layout effect: "Place and next" opens its next dialog in the same commit, and that dialog
  // remembers the element focused by then as the one to return to.
  useLayoutEffect(() => {
    const previous = previousListRef.current;
    const noteIds = orderedNotes.map((note) => note.id);
    previousListRef.current = { listSetupKey, noteIds };
    if (!previous || previous.listSetupKey !== listSetupKey) {
      departedRowRef.current = null;
      return;
    }
    const listedNoteIds = new Set(noteIds);
    if (previous.noteIds.every((noteId) => listedNoteIds.has(noteId))) return;
    rowsShiftedAtRef.current = performance.now();

    const lastFocused = lastFocusedControlRef.current;
    if (!lastFocused || listedNoteIds.has(lastFocused.noteId)) return;
    lastFocusedControlRef.current = null;
    departedRowRef.current = { ...lastFocused, noteIdsBefore: previous.noteIds };
    settleFocusOfDepartedRow();
  }, [orderedNotes, listSetupKey, settleFocusOfDepartedRow]);
  // After every render, so also the one that closes a dialog (whose cleanup runs before this).
  useEffect(settleFocusOfDepartedRow);

  const onFocus = useCallback((event: FocusEvent<HTMLElement>) => {
    lastFocusedControlRef.current = focusedRowControl(event.target) ?? lastFocusedControlRef.current;
  }, []);
  const onClickCapture = useCallback((event: MouseEvent<HTMLElement>) => {
    if (performance.now() - rowsShiftedAtRef.current >= ROW_SHIFT_CLICK_GUARD_MS) return;
    event.preventDefault();
    event.stopPropagation();
  }, []);
  // Focus follows to the next row, so a held Enter would otherwise work through the whole list.
  const onKeyDownCapture = useCallback((event: KeyboardEvent<HTMLElement>) => {
    if (event.repeat && event.key === 'Enter') event.preventDefault();
  }, []);

  return { listHandlers: { onFocus, onClickCapture, onKeyDownCapture } };
}
