// Keyboard model for the Search results: a roving focus (the highlighted row is the one tabbable
// row and holds real focus, so screen readers follow it without aria-activedescendant). Arrow
// Down from the query box enters the list, Arrow Up from the first row returns to it, Enter opens
// the highlighted hit. Moving past the rendered window grows the window first.
// The highlight is held by note id, not row index: when results re-rank (full results replacing a
// text-only preview), it stays on the same note rather than jumping to whatever took its slot.

import { useCallback, useEffect, useMemo, useState, type KeyboardEvent, type RefObject } from 'react';

/** The attribute each result row's focusable element carries, with its index in the results. */
export const SEARCH_RESULT_INDEX_ATTRIBUTE = 'data-search-result-index';

/** On a passage's "Open here" button: its passage index, beside the row's result index. */
export const SEARCH_PASSAGE_INDEX_ATTRIBUTE = 'data-search-passage-index';

/** No row is highlighted. */
export const NO_HIGHLIGHTED_RESULT = -1;

interface PendingResultFocus {
  noteId: string;
  /** Focus this passage of the row instead of its title, when it still exists. */
  passageIndex: number | null;
  preventScroll: boolean;
}

export interface HighlightResultOptions {
  focus?: boolean;
  preventScroll?: boolean;
  passageIndex?: number | null;
}

interface SearchResultKeyboardOptions {
  /** The results' note ids, in row order. */
  resultNoteIds: readonly string[];
  visibleCount: number;
  /** Grow the rendered window so it shows at least `count` rows. */
  ensureVisibleCount: (count: number) => void;
  listElementRef: RefObject<HTMLElement | null>;
  searchInputRef: RefObject<HTMLInputElement | null>;
  onOpenResult: (index: number) => void;
  /** The note to highlight at mount (the hit opened before an editor visit), if any. */
  initialHighlightedNoteId: string | null;
}

export interface SearchResultKeyboard {
  /** The highlighted note's row index now, or NO_HIGHLIGHTED_RESULT. */
  highlightedIndex: number;
  /** Highlight a row (clamped to the results), optionally moving focus to it once rendered. */
  highlightResult: (index: number, options?: HighlightResultOptions) => void;
  clearHighlight: () => void;
  onSearchInputKeyDown: (event: KeyboardEvent<HTMLInputElement>) => void;
  onResultKeyDown: (event: KeyboardEvent<HTMLElement>, index: number) => void;
  onResultFocus: (index: number) => void;
}

export function useSearchResultKeyboard({
  resultNoteIds, visibleCount, ensureVisibleCount, listElementRef, searchInputRef, onOpenResult,
  initialHighlightedNoteId,
}: SearchResultKeyboardOptions): SearchResultKeyboard {
  const [highlightedNoteId, setHighlightedNoteId] = useState<string | null>(initialHighlightedNoteId);
  const [pendingFocus, setPendingFocus] = useState<PendingResultFocus | null>(null);
  const resultCount = resultNoteIds.length;
  const highlightedIndex = useMemo(
    () => (highlightedNoteId === null ? NO_HIGHLIGHTED_RESULT : resultNoteIds.indexOf(highlightedNoteId)),
    [highlightedNoteId, resultNoteIds],
  );

  // Focus waits for the row to exist: a highlight past the window renders a frame later.
  useEffect(() => {
    if (!pendingFocus) return;
    const pendingIndex = resultNoteIds.indexOf(pendingFocus.noteId);
    if (pendingIndex < 0) {
      setPendingFocus(null);
      return;
    }
    const resultSelector = `[${SEARCH_RESULT_INDEX_ATTRIBUTE}="${pendingIndex}"]`;
    const row = listElementRef.current?.querySelector<HTMLElement>(`${resultSelector}:not([${SEARCH_PASSAGE_INDEX_ATTRIBUTE}])`);
    if (!row) return;
    // A passage gone after revalidation falls back to the row's title.
    const passage = pendingFocus.passageIndex === null ? null : listElementRef.current?.querySelector<HTMLElement>(
      `${resultSelector}[${SEARCH_PASSAGE_INDEX_ATTRIBUTE}="${pendingFocus.passageIndex}"]`,
    );
    (passage ?? row).focus({ preventScroll: pendingFocus.preventScroll });
    setPendingFocus(null);
  }, [pendingFocus, visibleCount, listElementRef, resultNoteIds]);

  const highlightResult = useCallback((index: number, options?: HighlightResultOptions) => {
    if (resultCount === 0) return;
    const clampedIndex = Math.min(Math.max(index, 0), resultCount - 1);
    if (clampedIndex >= visibleCount) ensureVisibleCount(clampedIndex + 1);
    const noteId = resultNoteIds[clampedIndex];
    setHighlightedNoteId(noteId);
    if (options?.focus) {
      setPendingFocus({
        noteId, passageIndex: options.passageIndex ?? null, preventScroll: options.preventScroll ?? false,
      });
    }
  }, [resultCount, resultNoteIds, visibleCount, ensureVisibleCount]);

  const clearHighlight = useCallback(() => {
    setHighlightedNoteId(null);
    setPendingFocus(null);
  }, []);

  const onSearchInputKeyDown = useCallback((event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== 'ArrowDown' || resultCount === 0) return;
    event.preventDefault();
    highlightResult(highlightedIndex === NO_HIGHLIGHTED_RESULT ? 0 : highlightedIndex, { focus: true });
  }, [resultCount, highlightedIndex, highlightResult]);

  const onResultKeyDown = useCallback((event: KeyboardEvent<HTMLElement>, index: number) => {
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      if (index + 1 < resultCount) highlightResult(index + 1, { focus: true });
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      if (index === 0) searchInputRef.current?.focus();
      else highlightResult(index - 1, { focus: true });
    } else if (event.key === 'Home') {
      event.preventDefault();
      highlightResult(0, { focus: true });
    } else if (event.key === 'Enter') {
      // Handled here rather than left to the button's synthetic click, so Enter and click share
      // one path and a held-down Enter cannot open twice.
      event.preventDefault();
      if (!event.repeat) onOpenResult(index);
    }
  }, [resultCount, highlightResult, searchInputRef, onOpenResult]);

  const onResultFocus = useCallback((index: number) => {
    const noteId = resultNoteIds[index];
    if (noteId !== undefined) setHighlightedNoteId(noteId);
  }, [resultNoteIds]);

  return { highlightedIndex, highlightResult, clearHighlight, onSearchInputKeyDown, onResultKeyDown, onResultFocus };
}
