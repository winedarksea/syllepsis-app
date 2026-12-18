// The search-centred web of results: a query box, a Filters dialog, and ranked hits
// fused from exact + BM25 + vector retrieval (RRF). A click or Enter opens a hit in Read mode, at
// the top from its title or at a passage from "Open here"; the related-notes carousel follows the
// highlighted hit. Also supports cross-book search.
// The session (query, filters, results, window, scroll, opened hit) is held across an editor
// visit, so Back returns to it as it was left (search/useHeldSearchSession.ts).
// Rows stay still while a search settles: progress lives in a fixed-height slot, the highlight
// follows the note not the row index, and a re-rank is held or scroll-anchored
// (search/useSearchResultsStability.ts).

import { useCallback, useEffect, useId, useMemo, useRef, useState } from 'react';
import { useStore } from '../lib/store';
import { PageHeader } from '../components/PageHeader';
import { EmptyState } from '../components/EmptyState';
import { RelatedCarousel } from '../components/RelatedCarousel';
import { CollectedNotesBar } from '../collected/CollectedNotesButton';
import { Icon } from '../components/Icon';
import { DescribedErrorMessage } from '../components/DescribedErrorMessage';
import type { CrossBookNote, SearchResults } from '../types';
import {
  activeSearchFilterCount, DEFAULT_SEARCH_FILTERS, searchFiltersForCategories, searchRequestKey, searchRequestKeyQuery,
  type SearchFilterState,
} from './search/searchFilters';
import { SearchFiltersDialog } from './search/SearchFiltersDialog';
import { SearchFilterChips } from './search/SearchFilterChips';
import { LocalSearchApiHint } from './search/LocalSearchApiHint';
import { CrossBookHitList, SearchHitList } from './search/SearchResultsList';
import { useSearchRequests } from './search/useSearchRequests';
import {
  buildHeldSearchSession, openedPassageIndex, peekHeldSearchSession, useHeldSearchSession, type OpenedSearchHit,
} from './search/useHeldSearchSession';
import { useSearchResultKeyboard } from './search/useSearchResultKeyboard';
import { useSearchResultsStability } from './search/useSearchResultsStability';
import { useSearchPassageCap } from './search/useSearchPassageCap';
import { SearchStatusSlot } from './search/SearchStatusSlot';
import { patchSavedNotesIntoSearchResults } from './search/patchSavedNotesIntoSearchHits';
import { searchPassageLanding } from '../lib/searchPassageLanding';
import './SearchView.css';

/** Rows rendered at first, and added each time the end of the window is reached. */
export const SEARCH_RESULTS_WINDOW_SIZE = 15;

const FILTERS_BUTTON_ICON_SIZE_PX = 16;

export const SEARCH_THIS_BOOK_PLACEHOLDER = 'Search this book';
export const SEARCH_OTHER_BOOKS_PLACEHOLDER = 'Search your other books…';

export const OPENED_HIT_NO_LONGER_MATCHES_MESSAGE = 'That note no longer matches this search';

/** Focus may move to a result only when the user is not already somewhere else (typing a query). */
function focusIsInListOrNowhere(list: HTMLElement | null): boolean {
  const active = document.activeElement;
  return !active || active === document.body || (list?.contains(active) ?? false);
}

export function SearchView() {
  const { openEditor, categories, searchCategoryFilterRequest, consumeSearchCategoryFilterRequest } = useStore();
  // "Search in this category" (CategoryView) asks for a fresh search in that category, so it wins
  // over a held session. Peeked here (StrictMode runs initialisers twice), consumed in an effect.
  const [categoryFilterRequestAtMount] = useState(() => useStore.getState().searchCategoryFilterRequest);
  const [heldAtMount] = useState(() => (categoryFilterRequestAtMount ? null : peekHeldSearchSession()));
  const held = heldAtMount?.state ?? null;

  const [query, setQuery] = useState(held?.query ?? '');
  const [filters, setFilters] = useState<SearchFilterState>(() => (
    held?.filters ?? (categoryFilterRequestAtMount
      ? searchFiltersForCategories(categoryFilterRequestAtMount)
      : DEFAULT_SEARCH_FILTERS)
  ));
  // Not held across an editor visit: Back returns to the results, not to an open dialog.
  const [filtersDialogOpen, setFiltersDialogOpen] = useState(false);
  const closeFiltersDialog = useCallback(() => setFiltersDialogOpen(false), []);
  const [visibleCount, setVisibleCount] = useState(held?.visibleCount ?? SEARCH_RESULTS_WINDOW_SIZE);
  const [notice, setNotice] = useState<string | null>(null);
  const openedHitRef = useRef<OpenedSearchHit | null>(held?.openedHit ?? null);
  const filtersDialogId = useId();
  const listRef = useRef<HTMLUListElement | null>(null);
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  // Every request is consumed, so none lingers to filter a later plain visit. One raised while
  // Search is already showing is applied here; the one read at mount already was.
  useEffect(() => {
    if (!searchCategoryFilterRequest) return;
    consumeSearchCategoryFilterRequest(searchCategoryFilterRequest);
    if (searchCategoryFilterRequest === categoryFilterRequestAtMount) return;
    setQuery('');
    setFilters(searchFiltersForCategories(searchCategoryFilterRequest));
    searchInputRef.current?.focus();
  }, [searchCategoryFilterRequest, categoryFilterRequestAtMount, consumeSearchCategoryFilterRequest]);
  const scrollContainerRef = useRef<HTMLDivElement | null>(null);
  const highlightedIndexRef = useRef<number>(-1);
  const passageCap = useSearchPassageCap();
  const stability = useSearchResultsStability({ scrollContainerRef, listRef, highlightedIndexRef });

  // Notes saved in the editor show their new title at once; the snippet waits for revalidation.
  const [restoredShown] = useState(() => (heldAtMount ? {
    ...heldAtMount.state.shown,
    results: patchSavedNotesIntoSearchResults(heldAtMount.state.shown.results, heldAtMount.savedNotes),
  } : null));
  const [restoredHeldUpdatedResults] = useState(() => (heldAtMount
    ? patchSavedNotesIntoSearchResults(heldAtMount.state.heldUpdatedResults, heldAtMount.savedNotes)
    : null));
  const requests = useSearchRequests({
    query, filters, restored: restoredShown, restoredFreshAsOf: heldAtMount?.marks ?? null, restoredHeldUpdatedResults,
    shouldHoldUpdatedResults: stability.shouldHoldUpdatedResults,
    onBeforeShownResultsReordered: stability.onBeforeShownResultsReordered,
  });
  const hits = useMemo(() => requests.results?.hits ?? [], [requests.results]);
  const hitNoteIds = useMemo(() => hits.map((hit) => hit.note_id), [hits]);
  // A row rendered for an older query (a new one is still debouncing) opens nothing: the press
  // was aimed at a list that is about to change.
  const requestKey = searchRequestKey(query, filters);
  const shownResultsAreForCurrentRequest = requests.resultsRequestKey === requestKey;
  // The query the shown results answer, which lags the box while a new search is debounced.
  const resultsQuery = requests.resultsRequestKey === null ? query : searchRequestKeyQuery(requests.resultsRequestKey);
  const crossBookNotes = requests.crossBookResults ?? [];
  const activeFilterCount = activeSearchFilterCount(filters);

  const ensureVisibleCount = useCallback((count: number) => {
    setVisibleCount((current) => Math.max(current, Math.ceil(count / SEARCH_RESULTS_WINDOW_SIZE) * SEARCH_RESULTS_WINDOW_SIZE));
  }, []);
  const revealMoreResults = useCallback(() => setVisibleCount((current) => current + SEARCH_RESULTS_WINDOW_SIZE), []);

  const openHitAt = useCallback((index: number) => {
    const hit = hits[index];
    if (!hit || !shownResultsAreForCurrentRequest) return;
    openedHitRef.current = { noteId: hit.note_id, index, passage: null };
    openEditor(hit.note_id, 'read');
  }, [hits, openEditor, shownResultsAreForCurrentRequest]);

  // "Open here": Read mode with Find on the passage. Back (the reading trail's Search stop)
  // restores this session and focuses the same passage.
  const openPassageAt = useCallback((index: number, passageIndex: number) => {
    const hit = hits[index];
    const passage = hit?.passages[passageIndex];
    if (!hit || !passage || !shownResultsAreForCurrentRequest) return;
    openedHitRef.current = { noteId: hit.note_id, index, passage: { quote: passage.quote, heading: passage.heading } };
    openEditor(hit.note_id, 'read', { passageLanding: searchPassageLanding(resultsQuery, passage) });
  }, [hits, openEditor, resultsQuery, shownResultsAreForCurrentRequest]);

  const keyboard = useSearchResultKeyboard({
    resultNoteIds: hitNoteIds,
    visibleCount,
    ensureVisibleCount,
    listElementRef: listRef,
    searchInputRef,
    onOpenResult: openHitAt,
    initialHighlightedNoteId: held?.openedHit?.noteId ?? null,
  });
  highlightedIndexRef.current = keyboard.highlightedIndex;
  const { highlightResult, clearHighlight } = keyboard;

  // Back from the editor: focus returns to the hit that was opened (the scroll is restored
  // separately, so focusing must not scroll).
  useEffect(() => {
    const opened = held?.openedHit;
    if (!opened) return;
    const passageIndex = openedPassageIndex(hits[opened.index], opened.passage);
    highlightResult(opened.index, { focus: true, preventScroll: true, passageIndex });
    // Mount only: later highlights come from the user.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // A new query or filter starts a new result list: back to the first window, no highlight.
  const requestKeyRef = useRef(requestKey);
  useEffect(() => {
    if (requestKeyRef.current === requestKey) return;
    requestKeyRef.current = requestKey;
    setVisibleCount(SEARCH_RESULTS_WINDOW_SIZE);
    clearHighlight();
    setNotice(null);
    openedHitRef.current = null;
  }, [requestKey, clearHighlight]);

  // Results that replace the list Back restored (a revalidation, or held results applied from the
  // pill) are reconciled with the opened hit after they render, so the highlight sees the new list.
  const [revalidatedResults, setRevalidatedResults] = useState<SearchResults | null>(null);
  const onRevalidated = useCallback((fresh: SearchResults | CrossBookNote[]) => {
    if (!Array.isArray(fresh)) setRevalidatedResults(fresh);
  }, []);
  const { applyHeldResults } = requests;
  const applyHeldResultsAndReconcileOpenedHit = useCallback(() => {
    const applied = applyHeldResults();
    if (applied) setRevalidatedResults(applied);
  }, [applyHeldResults]);
  useEffect(() => {
    if (!revalidatedResults) return;
    setRevalidatedResults(null);
    const opened = openedHitRef.current;
    if (!opened) return;
    const freshIndex = revalidatedResults.hits.findIndex((hit) => hit.note_id === opened.noteId);
    const focus = focusIsInListOrNowhere(listRef.current);
    if (freshIndex >= 0) {
      openedHitRef.current = { ...opened, index: freshIndex };
      const passageIndex = openedPassageIndex(revalidatedResults.hits[freshIndex], opened.passage);
      highlightResult(freshIndex, { focus, preventScroll: true, passageIndex });
      return;
    }
    openedHitRef.current = null;
    setNotice(OPENED_HIT_NO_LONGER_MATCHES_MESSAGE);
    if (revalidatedResults.hits.length > 0) highlightResult(opened.index, { focus });
  }, [revalidatedResults, highlightResult]);

  const attachHeldSessionScrollElement = useHeldSearchSession({
    heldAtMount,
    readSnapshot: () => buildHeldSearchSession({
      query, filters, visibleCount, openedHit: openedHitRef.current,
      shown: {
        results: requests.results, crossBookResults: requests.crossBookResults,
        resultsRequestKey: requests.resultsRequestKey,
      },
      heldUpdatedResults: requests.heldUpdatedResults,
    }),
    ready: requests.error === null,
    resultsFreshAsOf: requests.resultsFreshAsOf,
    requestKey,
    revalidateSilently: requests.revalidateSilently,
    onRevalidated,
  });

  const attachScrollElement = useCallback((element: HTMLDivElement | null) => {
    scrollContainerRef.current = element;
    attachHeldSessionScrollElement(element);
  }, [attachHeldSessionScrollElement]);

  const clearFilters = useCallback(() => setFilters(DEFAULT_SEARCH_FILTERS), []);
  const trimmedQuery = query.trim();
  const highlightedHit = keyboard.highlightedIndex >= 0 ? hits[keyboard.highlightedIndex] : undefined;
  const clearFiltersAction = activeFilterCount > 0
    ? { label: 'Clear filters', onClick: clearFilters, primary: false }
    : undefined;
  const showResultsSettled = !requests.loading && trimmedQuery !== '';
  const filteredCategoryLabels = filters.categories
    .map((name) => categories.find((category) => category.name === name)?.long_name || name);
  const emptyQueryDescription = filteredCategoryLabels.length > 0
    ? `Type to search in ${filteredCategoryLabels.join(', ')}.`
    : 'Type to search across every note.';

  return (
    <div className="search-root">
      <PageHeader alignToListColumn>
        {/* `.search-input` is the Cmd/Ctrl+K focus target (Workspace). */}
        <input
          ref={searchInputRef}
          className="search-input"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onKeyDown={keyboard.onSearchInputKeyDown}
          onFocus={requests.prepareSearch}
          placeholder={filters.allBooks ? SEARCH_OTHER_BOOKS_PLACEHOLDER : SEARCH_THIS_BOOK_PLACEHOLDER}
          aria-label="Search"
          autoFocus={!held?.openedHit}
        />
        <button
          type="button"
          className="btn btn--sm sv-filter-toggle"
          aria-haspopup="dialog"
          aria-expanded={filtersDialogOpen}
          aria-controls={filtersDialogOpen ? filtersDialogId : undefined}
          onClick={() => setFiltersDialogOpen(true)}
        >
          <Icon name="tune" size={FILTERS_BUTTON_ICON_SIZE_PX} />
          {activeFilterCount > 0 ? `Filters (${activeFilterCount})` : 'Filters'}
        </button>
      </PageHeader>

      {filtersDialogOpen && (
        <SearchFiltersDialog
          id={filtersDialogId}
          filters={filters}
          onChange={setFilters}
          facets={requests.results?.facets ?? []}
          activeFilterCount={activeFilterCount}
          onClearAll={clearFilters}
          onDismiss={closeFiltersDialog}
        />
      )}
      <SearchFilterChips filters={filters} onChange={setFilters} />
      <SearchStatusSlot
        progress={requests.progress}
        hasHeldUpdatedResults={requests.heldUpdatedResults !== null}
        onApplyHeldResults={applyHeldResultsAndReconcileOpenedHit}
      />

      <div className="sv-body" ref={attachScrollElement} onPointerDownCapture={stability.onResultsPointerDownCapture}>
        <div className="sv-notice" role="status">{notice}</div>
        {requests.error && <DescribedErrorMessage className="sv-state search-error" error={requests.error} />}
        {!trimmedQuery && (
          <EmptyState
            title={filters.allBooks ? 'Search other books' : 'Search your book'}
            description={filters.allBooks
              ? 'Find notes in your other tracked books by words in their titles and text.'
              : emptyQueryDescription}
          >
            {!filters.allBooks && <LocalSearchApiHint />}
          </EmptyState>
        )}

        {!filters.allBooks && requests.results && hits.length === 0 && showResultsSettled && (
          <EmptyState title={`No notes match “${trimmedQuery}”`} action={clearFiltersAction} />
        )}
        {!filters.allBooks && hits.length > 0 && (
          <SearchHitList
            hits={hits}
            visibleCount={visibleCount}
            onRevealMore={revealMoreResults}
            highlightedIndex={keyboard.highlightedIndex}
            listRef={listRef}
            query={resultsQuery.trim()}
            passageCap={passageCap}
            onOpen={openHitAt}
            onOpenPassage={openPassageAt}
            onKeyDown={keyboard.onResultKeyDown}
            onFocus={keyboard.onResultFocus}
          />
        )}

        {filters.allBooks && requests.crossBookResults !== null && crossBookNotes.length === 0 && showResultsSettled && (
          <EmptyState title={`No notes in other books match “${trimmedQuery}”`} action={clearFiltersAction} />
        )}
        {filters.allBooks && crossBookNotes.length > 0 && (
          <CrossBookHitList notes={crossBookNotes} visibleCount={visibleCount} onRevealMore={revealMoreResults} />
        )}
      </div>

      {/* The carousel's bar holds the collected notes button when it is shown. */}
      {!filters.allBooks && highlightedHit
        ? <RelatedCarousel noteId={highlightedHit.note_id} noteCategories={highlightedHit.categories} />
        : <CollectedNotesBar />}
    </div>
  );
}
