// Keyboard model for the Search results: a roving focus (the highlighted row is the one tabbable
// row and holds real focus, so screen readers follow it without aria-activedescendant). Arrow
// Down from the query box enters the list, Arrow Up from the first row returns to it, Enter opens
// the highlighted hit. Moving past the rendered window grows the window first.

import { useCallback, useEffect, useState, type KeyboardEvent, type RefObject } from 'react';

/** The attribute each result row's focusable element carries, with its index in the results. */
export const SEARCH_RESULT_INDEX_ATTRIBUTE = 'data-search-result-index';

/** On a passage's "Open here" button: its passage index, beside the row's result index. */
export const SEARCH_PASSAGE_INDEX_ATTRIBUTE = 'data-search-passage-index';

/** No row is highlighted. */
export const NO_HIGHLIGHTED_RESULT = -1;

interface PendingResultFocus {
  index: number;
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
  resultCount: number;
  visibleCount: number;
  /** Grow the rendered window so it shows at least `count` rows. */
  ensureVisibleCount: (count: number) => void;
  listElementRef: RefObject<HTMLElement | null>;
  searchInputRef: RefObject<HTMLInputElement | null>;
  onOpenResult: (index: number) => void;
  initialHighlightedIndex: number;
}

export interface SearchResultKeyboard {
  highlightedIndex: number;
  /** Highlight a row (clamped to the results), optionally moving focus to it once rendered. */
  highlightResult: (index: number, options?: HighlightResultOptions) => void;
  clearHighlight: () => void;
  onSearchInputKeyDown: (event: KeyboardEvent<HTMLInputElement>) => void;
  onResultKeyDown: (event: KeyboardEvent<HTMLElement>, index: number) => void;
  onResultFocus: (index: number) => void;
}

export function useSearchResultKeyboard({
  resultCount, visibleCount, ensureVisibleCount, listElementRef, searchInputRef, onOpenResult,
  initialHighlightedIndex,
}: SearchResultKeyboardOptions): SearchResultKeyboard {
  const [highlightedIndex, setHighlightedIndex] = useState(initialHighlightedIndex);
  const [pendingFocus, setPendingFocus] = useState<PendingResultFocus | null>(null);

  // Focus waits for the row to exist: a highlight past the window renders a frame later.
  useEffect(() => {
    if (!pendingFocus) return;
    const resultSelector = `[${SEARCH_RESULT_INDEX_ATTRIBUTE}="${pendingFocus.index}"]`;
    const row = listElementRef.current?.querySelector<HTMLElement>(`${resultSelector}:not([${SEARCH_PASSAGE_INDEX_ATTRIBUTE}])`);
    if (!row) return;
    // A passage gone after revalidation falls back to the row's title.
    const passage = pendingFocus.passageIndex === null ? null : listElementRef.current?.querySelector<HTMLElement>(
      `${resultSelector}[${SEARCH_PASSAGE_INDEX_ATTRIBUTE}="${pendingFocus.passageIndex}"]`,
    );
    (passage ?? row).focus({ preventScroll: pendingFocus.preventScroll });
    setPendingFocus(null);
  }, [pendingFocus, visibleCount, listElementRef]);

  const highlightResult = useCallback((index: number, options?: HighlightResultOptions) => {
    if (resultCount === 0) return;
    const clampedIndex = Math.min(Math.max(index, 0), resultCount - 1);
    if (clampedIndex >= visibleCount) ensureVisibleCount(clampedIndex + 1);
    setHighlightedIndex(clampedIndex);
    if (options?.focus) {
      setPendingFocus({
        index: clampedIndex, passageIndex: options.passageIndex ?? null, preventScroll: options.preventScroll ?? false,
      });
    }
  }, [resultCount, visibleCount, ensureVisibleCount]);

  const clearHighlight = useCallback(() => {
    setHighlightedIndex(NO_HIGHLIGHTED_RESULT);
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

  const onResultFocus = useCallback((index: number) => setHighlightedIndex(index), []);

  return { highlightedIndex, highlightResult, clearHighlight, onSearchInputKeyDown, onResultKeyDown, onResultFocus };
}
