// Keeps Search rows still while results update for the same query. Full results that re-rank a
// text-only preview are held when the user is acting on the rows (a pointer down in the list, a
// highlighted or focused row, an open row menu); otherwise they are applied with the top visible
// row kept at the same offset, by note id, so nothing moves under the reader's eye.

import { useCallback, useEffect, useLayoutEffect, useRef, type PointerEvent, type RefObject } from 'react';
import { NO_HIGHLIGHTED_RESULT } from './useSearchResultKeyboard';

/** On each result row: the note it shows, so the scroll anchor can find it after a re-rank. */
export const SEARCH_RESULT_NOTE_ID_ATTRIBUTE = 'data-search-result-note-id';

/** A row's note and its distance from the scroll container's top edge. */
export interface SearchScrollAnchor {
  noteId: string;
  offsetFromContainerTopPx: number;
}

/**
 * The first row whose bottom is below the container's top edge, or null when the list is at its
 * very top: there the new best match should lead, and nothing above the reader can shift.
 */
export function captureTopVisibleRowAnchor(container: HTMLElement): SearchScrollAnchor | null {
  if (container.scrollTop <= 0) return null;
  const containerTop = container.getBoundingClientRect().top;
  const rows = container.querySelectorAll<HTMLElement>(`[${SEARCH_RESULT_NOTE_ID_ATTRIBUTE}]`);
  for (const row of rows) {
    const rowRect = row.getBoundingClientRect();
    if (rowRect.bottom <= containerTop) continue;
    const noteId = row.getAttribute(SEARCH_RESULT_NOTE_ID_ATTRIBUTE);
    if (noteId === null) continue;
    return { noteId, offsetFromContainerTopPx: rowRect.top - containerTop };
  }
  return null;
}

/**
 * True when showing `freshNoteIds` would move a row the reader can see: a shown note changes slot
 * or leaves. Rows only appended below, or the same rows with new snippets, move nothing (a height
 * change is covered by the scroll anchor), so such an update need not wait behind the pill.
 */
export function updatedResultsWouldMoveShownRows(
  shownNoteIds: readonly string[], freshNoteIds: readonly string[],
): boolean {
  return shownNoteIds.some((noteId, index) => freshNoteIds[index] !== noteId);
}

/** Scrolls so the anchor's note sits where it was; a note no longer listed leaves the scroll. */
export function restoreScrollAnchor(container: HTMLElement, anchor: SearchScrollAnchor): void {
  const row = [...container.querySelectorAll<HTMLElement>(`[${SEARCH_RESULT_NOTE_ID_ATTRIBUTE}]`)]
    .find((candidate) => candidate.getAttribute(SEARCH_RESULT_NOTE_ID_ATTRIBUTE) === anchor.noteId);
  if (!row) return;
  const offsetNow = row.getBoundingClientRect().top - container.getBoundingClientRect().top;
  container.scrollTop += offsetNow - anchor.offsetFromContainerTopPx;
}

interface SearchResultsStabilityOptions {
  scrollContainerRef: RefObject<HTMLElement | null>;
  listRef: RefObject<HTMLElement | null>;
  /** The highlighted row's index, read when results land. */
  highlightedIndexRef: RefObject<number>;
}

export interface SearchResultsStability {
  shouldHoldUpdatedResults: () => boolean;
  onBeforeShownResultsReordered: () => void;
  /** On the scroll container (capture phase): notes a pointer pressed inside the list. */
  onResultsPointerDownCapture: (event: PointerEvent<HTMLElement>) => void;
}

export function useSearchResultsStability({
  scrollContainerRef, listRef, highlightedIndexRef,
}: SearchResultsStabilityOptions): SearchResultsStability {
  const pointerDownInListRef = useRef(false);
  const pendingAnchorRef = useRef<SearchScrollAnchor | null>(null);

  useEffect(() => {
    const releasePointer = () => { pointerDownInListRef.current = false; };
    window.addEventListener('pointerup', releasePointer);
    window.addEventListener('pointercancel', releasePointer);
    return () => {
      window.removeEventListener('pointerup', releasePointer);
      window.removeEventListener('pointercancel', releasePointer);
    };
  }, []);

  const onResultsPointerDownCapture = useCallback((event: PointerEvent<HTMLElement>) => {
    if (listRef.current?.contains(event.target as Node)) pointerDownInListRef.current = true;
  }, [listRef]);

  const shouldHoldUpdatedResults = useCallback(() => {
    const list = listRef.current;
    if (!list) return false;
    const highlighted = (highlightedIndexRef.current ?? NO_HIGHLIGHTED_RESULT) !== NO_HIGHLIGHTED_RESULT;
    const focusInList = list.contains(document.activeElement);
    const rowMenuOpen = list.querySelector('[aria-expanded="true"]') !== null;
    return pointerDownInListRef.current || highlighted || focusInList || rowMenuOpen;
  }, [listRef, highlightedIndexRef]);

  const onBeforeShownResultsReordered = useCallback(() => {
    const container = scrollContainerRef.current;
    pendingAnchorRef.current = container ? captureTopVisibleRowAnchor(container) : null;
  }, [scrollContainerRef]);

  // No deps: the reordered rows commit in the render right after the anchor is taken.
  useLayoutEffect(() => {
    const anchor = pendingAnchorRef.current;
    const container = scrollContainerRef.current;
    if (!anchor || !container) return;
    pendingAnchorRef.current = null;
    restoreScrollAnchor(container, anchor);
  });

  return { shouldHoldUpdatedResults, onBeforeShownResultsReordered, onResultsPointerDownCapture };
}
