// The Search view's backend requests: a debounced search per query/filter change (with a quick
// text-only preview while a slow full search runs), cross-book search, and the one silent
// revalidation a restored session makes when the book changed while it was held.
// Full results that land after the preview, and a revalidation's results, can move rows the user
// is acting on: the view can hold them behind an "Updated results" pill (shouldHoldUpdatedResults)
// instead of applying them; applied ones keep the top visible row still (scroll anchor).

import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { currentBookChangeMarks, type BookChangeMarks } from '../../lib/bookChangeMarks';
import { describeError, type DescribedError } from '../../lib/describeError';
import type { CrossBookNote, SearchResults } from '../../types';
import { buildBackendSearchFilter, searchRequestKey, type SearchFilterState } from './searchFilters';
import { updatedResultsWouldMoveShownRows } from './useSearchResultsStability';

/** Typing pause before a search is sent. */
export const SEARCH_DEBOUNCE_MS = 300;
/** How long the full search may take before text-only hits are shown while it finishes. */
export const LEXICAL_PREVIEW_DELAY_MS = 400;

/** What a session shows; held across an editor visit and restored as is. */
export interface ShownSearchResults {
  results: SearchResults | null;
  crossBookResults: CrossBookNote[] | null;
  /** The searchRequestKey these results answer (null before any search). */
  resultsRequestKey: string | null;
}

/** What the status slot says about the search in flight. */
export type SearchProgress =
  /** Nothing in flight (or only a silent revalidation). */
  | 'idle'
  /** A search is running and nothing for its query is shown yet. */
  | 'searching'
  /** Text-only matches are shown while the full (meaning) search finishes. */
  | 'text-matches-shown';

interface SearchRequestsOptions {
  query: string;
  filters: SearchFilterState;
  /** Results restored from a held session: shown at once, and not re-requested for their key. */
  restored: ShownSearchResults | null;
  /** The marks the restored results are current as of. */
  restoredFreshAsOf: BookChangeMarks | null;
  /** Full results a restored session held behind "Updated results": still held after Back. */
  restoredHeldUpdatedResults: SearchResults | null;
  /** Asked when full results (over a text-only preview, or from a revalidation) would move shown
   * rows: true holds them back until applyHeldResults (the user is acting on the rows). */
  shouldHoldUpdatedResults: () => boolean;
  /** Called just before results for the shown query replace the rows on screen, so the view can
   * note its scroll anchor. */
  onBeforeShownResultsReordered: () => void;
}

export interface SearchRequests extends ShownSearchResults {
  loading: boolean;
  progress: SearchProgress;
  /** Full results held back (shouldHoldUpdatedResults said so), newer than `results`. */
  heldUpdatedResults: SearchResults | null;
  /** Shows the held full results and returns them (null when none were held). */
  applyHeldResults: () => SearchResults | null;
  error: DescribedError | null;
  /** Book-change marks taken before the request whose results are shown. */
  resultsFreshAsOf: BookChangeMarks;
  /** Re-runs the search for `expectedRequestKey` without a loading state; resolves with the
   * fresh results once shown, or null when the query/filters moved on, it failed, a newer search
   * superseded it, or the results were held behind "Updated results" (see applyHeldResults). */
  revalidateSilently: (expectedRequestKey: string) => Promise<SearchResults | CrossBookNote[] | null>;
  /** Asks the backend to get the first query's work done ahead (search box focused). */
  prepareSearch: () => void;
}

const EMPTY_SHOWN_RESULTS: ShownSearchResults = { results: null, crossBookResults: null, resultsRequestKey: null };

interface HeldUpdatedResults {
  results: SearchResults;
  marksAtStart: BookChangeMarks;
}

export function useSearchRequests({
  query, filters, restored, restoredFreshAsOf, restoredHeldUpdatedResults, shouldHoldUpdatedResults,
  onBeforeShownResultsReordered,
}: SearchRequestsOptions): SearchRequests {
  const [shown, setShown] = useState<ShownSearchResults>(restored ?? EMPTY_SHOWN_RESULTS);
  const shownRef = useRef(shown);
  shownRef.current = shown;
  const [resultsFreshAsOf, setResultsFreshAsOf] = useState<BookChangeMarks>(
    () => restoredFreshAsOf ?? currentBookChangeMarks(),
  );
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<DescribedError | null>(null);
  const [textMatchesShown, setTextMatchesShown] = useState(false);
  // Restored held results are as fresh as the restored session: its marks are the conservative bound.
  const [heldUpdatedResults, setHeldUpdatedResults] = useState<HeldUpdatedResults | null>(
    () => (restoredHeldUpdatedResults && restoredFreshAsOf
      ? { results: restoredHeldUpdatedResults, marksAtStart: restoredFreshAsOf }
      : null),
  );
  // Read when a response lands, so they are the view's current callbacks, not the request's.
  const shouldHoldUpdatedResultsRef = useRef(shouldHoldUpdatedResults);
  shouldHoldUpdatedResultsRef.current = shouldHoldUpdatedResults;
  const onBeforeShownResultsReorderedRef = useRef(onBeforeShownResultsReordered);
  onBeforeShownResultsReorderedRef.current = onBeforeShownResultsReordered;
  // Responses can arrive out of order; only the most recently issued request may update state.
  const latestRequestIdRef = useRef(0);
  const latestQueryAndFiltersRef = useRef({ query, filters });
  latestQueryAndFiltersRef.current = { query, filters };

  const requestKey = searchRequestKey(query, filters);
  // The restored results already answer this key: no request until the query or filters change.
  // Cleared on the first change rather than on first use, so StrictMode's second effect run skips too.
  const restoredRequestKeyRef = useRef(restored?.resultsRequestKey ?? null);

  // The pending text-only preview belongs to one request; a newer request cancels it.
  const lexicalPreviewTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const cancelLexicalPreview = useCallback(() => {
    if (lexicalPreviewTimerRef.current !== null) clearTimeout(lexicalPreviewTimerRef.current);
    lexicalPreviewTimerRef.current = null;
  }, []);
  useEffect(() => cancelLexicalPreview, [cancelLexicalPreview]);

  // Search opened: the backend readies the corpus, index and query model before the first query
  // (a cold model takes seconds on a phone). Best effort: a failure surfaces on the search itself.
  const prepareSearch = useCallback(() => {
    api.prepareSearch().catch(() => undefined);
  }, []);
  useEffect(() => { prepareSearch(); }, [prepareSearch]);

  const startRequest = useCallback(() => {
    cancelLexicalPreview();
    // A newer request answers a newer question: held results and the preview flag are stale.
    setHeldUpdatedResults(null);
    setTextMatchesShown(false);
    const requestId = ++latestRequestIdRef.current;
    return { isLatestRequest: () => requestId === latestRequestIdRef.current, marksAtStart: currentBookChangeMarks() };
  }, [cancelLexicalPreview]);

  // Results for the shown key that may re-rank its rows: held while the user acts on the rows,
  // otherwise shown with the scroll anchored. Returns true when held.
  const showOrHoldUpdatedResults = useCallback((results: SearchResults, marksAtStart: BookChangeMarks, key: string) => {
    const current = shownRef.current;
    const shownNoteIds = current.resultsRequestKey === key ? (current.results?.hits ?? []).map((hit) => hit.note_id) : [];
    const freshNoteIds = results.hits.map((hit) => hit.note_id);
    if (updatedResultsWouldMoveShownRows(shownNoteIds, freshNoteIds) && shouldHoldUpdatedResultsRef.current()) {
      setHeldUpdatedResults({ results, marksAtStart });
      return true;
    }
    onBeforeShownResultsReorderedRef.current();
    setShown({ results, crossBookResults: null, resultsRequestKey: key });
    setResultsFreshAsOf(marksAtStart);
    return false;
  }, []);

  const runSearch = useCallback((searchQuery: string, searchFilters: SearchFilterState) => {
    // Starting a request also abandons any in-flight one, so its late response is ignored.
    const { isLatestRequest, marksAtStart } = startRequest();
    const key = searchRequestKey(searchQuery, searchFilters);
    if (!searchQuery.trim()) {
      setLoading(false);
      setError(null);
      setShown({ ...EMPTY_SHOWN_RESULTS, resultsRequestKey: key });
      return;
    }
    setLoading(true);
    setError(null);
    const showResults = (results: SearchResults | null, crossBookResults: CrossBookNote[] | null) => {
      setShown({ results, crossBookResults, resultsRequestKey: key });
      setResultsFreshAsOf(marksAtStart);
    };
    if (searchFilters.allBooks) {
      api.searchAcrossBooks(searchQuery)
        .then((crossBookResults) => { if (isLatestRequest()) showResults(null, crossBookResults); })
        .catch((e) => { if (isLatestRequest()) setError(describeError(e)); })
        .finally(() => { if (isLatestRequest()) setLoading(false); });
      return;
    }
    const backendFilter = buildBackendSearchFilter(searchFilters);
    let fullResultsArrived = false;
    let textPreviewShown = false;
    // A slow full search usually means the embedder is loading: show text matches meanwhile.
    const lexicalTimer = setTimeout(() => {
      lexicalPreviewTimerRef.current = null;
      api.search(searchQuery, backendFilter, { lexicalOnly: true })
        .then((results) => {
          if (!isLatestRequest() || fullResultsArrived) return;
          textPreviewShown = true;
          setTextMatchesShown(true);
          showResults(results, null);
        })
        .catch(() => undefined); // The full search reports its own error.
    }, LEXICAL_PREVIEW_DELAY_MS);
    lexicalPreviewTimerRef.current = lexicalTimer;
    api.search(searchQuery, backendFilter)
      .then((results) => {
        fullResultsArrived = true;
        if (!isLatestRequest()) return;
        setError(null);
        setTextMatchesShown(false);
        if (textPreviewShown) showOrHoldUpdatedResults(results, marksAtStart, key);
        else showResults(results, null);
      })
      .catch((e) => { if (isLatestRequest()) setError(describeError(e)); })
      .finally(() => {
        fullResultsArrived = true;
        clearTimeout(lexicalTimer);
        if (lexicalPreviewTimerRef.current === lexicalTimer) lexicalPreviewTimerRef.current = null;
        if (isLatestRequest()) setLoading(false);
      });
  }, [startRequest, showOrHoldUpdatedResults]);

  useEffect(() => {
    if (restoredRequestKeyRef.current === requestKey) return undefined;
    restoredRequestKeyRef.current = null;
    const { query: searchQuery, filters: searchFilters } = latestQueryAndFiltersRef.current;
    const debounceTimer = setTimeout(() => runSearch(searchQuery, searchFilters), SEARCH_DEBOUNCE_MS);
    return () => clearTimeout(debounceTimer);
  }, [requestKey, runSearch]);

  const revalidateSilently = useCallback(async (expectedRequestKey: string): Promise<SearchResults | CrossBookNote[] | null> => {
    const { query: searchQuery, filters: searchFilters } = latestQueryAndFiltersRef.current;
    const key = searchRequestKey(searchQuery, searchFilters);
    // The user changed the search since this was scheduled: their own search answers it, and
    // starting a request here would supersede it.
    if (key !== expectedRequestKey || !searchQuery.trim()) return null;
    const { isLatestRequest, marksAtStart } = startRequest();
    try {
      if (searchFilters.allBooks) {
        const crossBookResults = await api.searchAcrossBooks(searchQuery);
        if (!isLatestRequest()) return null;
        setShown({ results: null, crossBookResults, resultsRequestKey: key });
        setResultsFreshAsOf(marksAtStart);
        return crossBookResults;
      }
      const results = await api.search(searchQuery, buildBackendSearchFilter(searchFilters));
      if (!isLatestRequest()) return null;
      // Back focuses the opened row, so a revalidation that re-ranks waits like full results do.
      const held = showOrHoldUpdatedResults(results, marksAtStart, key);
      return held ? null : results;
    } catch (e) {
      if (isLatestRequest()) setError(describeError(e));
      return null;
    } finally {
      // Same key re-typed: this may have superseded a user search that set loading.
      if (isLatestRequest()) setLoading(false);
    }
  }, [startRequest, showOrHoldUpdatedResults]);

  const applyHeldResults = useCallback((): SearchResults | null => {
    if (!heldUpdatedResults) return null;
    onBeforeShownResultsReorderedRef.current();
    setShown((current) => ({ ...current, results: heldUpdatedResults.results, crossBookResults: null }));
    setResultsFreshAsOf(heldUpdatedResults.marksAtStart);
    setHeldUpdatedResults(null);
    return heldUpdatedResults.results;
  }, [heldUpdatedResults]);

  let progress: SearchProgress = 'idle';
  if (loading) progress = textMatchesShown ? 'text-matches-shown' : 'searching';

  return {
    ...shown, loading, progress, heldUpdatedResults: heldUpdatedResults?.results ?? null, applyHeldResults,
    error, resultsFreshAsOf, revalidateSilently, prepareSearch,
  };
}
