// The Search view's side of heldListViewStore: what a session holds while a hit is open in the
// editor, and the one silent revalidation on Back when the book changed meanwhile. Held only
// across an editor visit (the workspace drops it on a move to any other view).

import { useEffect, useRef } from 'react';
import { runDeferredRevalidation, type BookChangeMarks } from '../../lib/bookChangeMarks';
import { peekHeldListView, type HeldListViewOnReturn } from '../../lib/heldListViewStore';
import { useHeldListView } from '../../lib/useHeldListView';
import { useStore } from '../../lib/store';
import type { CrossBookNote, SearchHit, SearchResults } from '../../types';
import { searchRequestKey, type SearchFilterState } from './searchFilters';
import type { ShownSearchResults } from './useSearchRequests';

/** Search has one instance, so one held-view key. */
const SEARCH_HELD_KEY = 'search';

export interface OpenedSearchHit {
  noteId: string;
  /** Its row index when opened: where focus lands if the note no longer matches. */
  index: number;
  /** The passage opened with "Open here", or null for the title; Back focuses it again. Held by
   * identity, not position: a revalidation after an edit re-ranks or drops passages. */
  passage: OpenedSearchPassage | null;
}

export interface OpenedSearchPassage {
  quote: string;
  heading: string | null;
}

/** The opened passage's index among `hit`'s passages now; null (focus the row's title) when it
 * was the title that was opened, or the passage is gone. */
export function openedPassageIndex(hit: SearchHit | undefined, opened: OpenedSearchPassage | null): number | null {
  if (!hit || !opened) return null;
  const index = hit.passages.findIndex((passage) => passage.quote === opened.quote && passage.heading === opened.heading);
  return index >= 0 ? index : null;
}

export interface HeldSearchSession {
  query: string;
  filters: SearchFilterState;
  shown: ShownSearchResults;
  /** Full results newer than `shown`, held behind "Updated results" when the session was left;
   * Back restores them still held, since it highlights the opened row. */
  heldUpdatedResults: SearchResults | null;
  visibleCount: number;
  openedHit: OpenedSearchHit | null;
}

/** The session to hold as the view unmounts. With no opened hit, Back highlights no row, so
 * nothing is worth holding results back for: the newest full results become the shown ones. */
export function buildHeldSearchSession(session: HeldSearchSession): HeldSearchSession {
  if (session.heldUpdatedResults === null || session.openedHit !== null) return session;
  return {
    ...session,
    shown: { ...session.shown, results: session.heldUpdatedResults, crossBookResults: null },
    heldUpdatedResults: null,
  };
}

export function peekHeldSearchSession(): HeldListViewOnReturn<HeldSearchSession> | null {
  return peekHeldListView<HeldSearchSession>('search', SEARCH_HELD_KEY, useStore.getState().book?.path ?? null);
}

interface HeldSearchSessionOptions {
  heldAtMount: HeldListViewOnReturn<HeldSearchSession> | null;
  /** Read at unmount: opening a hit sets the opened hit in the same event that unmounts the view. */
  readSnapshot: () => HeldSearchSession;
  ready: boolean;
  resultsFreshAsOf: BookChangeMarks;
  /** The current searchRequestKey: a change cancels a revalidation that has not run yet. */
  requestKey: string;
  revalidateSilently: (expectedRequestKey: string) => Promise<SearchResults | CrossBookNote[] | null>;
  onRevalidated: (fresh: SearchResults | CrossBookNote[]) => void;
}

/** Returns the scroll element binding for the results container. */
export function useHeldSearchSession({
  heldAtMount, readSnapshot, ready, resultsFreshAsOf, requestKey, revalidateSilently, onRevalidated,
}: HeldSearchSessionOptions): (element: HTMLElement | null) => void {
  const { attachScrollElement, recordShownStateFreshAsOf } = useHeldListView<HeldSearchSession>({
    view: 'search', key: SEARCH_HELD_KEY, snapshot: readSnapshot, ready,
  });

  useEffect(() => {
    recordShownStateFreshAsOf(resultsFreshAsOf);
  }, [resultsFreshAsOf, recordShownStateFreshAsOf]);

  const onRevalidatedRef = useRef(onRevalidated);
  onRevalidatedRef.current = onRevalidated;
  const revalidateSilentlyRef = useRef(revalidateSilently);
  revalidateSilentlyRef.current = revalidateSilently;

  // Results held mid-typing answer an older key; the request hook then runs a normal search, so
  // a revalidation would only duplicate it.
  const heldRequestKey = heldAtMount === null
    ? null
    : searchRequestKey(heldAtMount.state.query, heldAtMount.state.filters);
  const heldResultsAnswerHeldQuery = heldRequestKey !== null && heldAtMount?.state.shown.resultsRequestKey === heldRequestKey;
  // Once the user changes the query or filters, the held search is no longer worth revalidating.
  const stillShowingHeldSearch = requestKey === heldRequestKey;
  const shouldRevalidateOnReturn = heldAtMount !== null && heldAtMount.changed && heldResultsAnswerHeldQuery
    && stillShowingHeldSearch;

  useEffect(() => {
    if (!shouldRevalidateOnReturn || heldRequestKey === null) return undefined;
    let cancelled = false;
    // Deferred like the Notebox: opening another hit quickly cancels it.
    const cancelRevalidation = runDeferredRevalidation(() => {
      void revalidateSilentlyRef.current(heldRequestKey).then((fresh) => {
        if (fresh && !cancelled) onRevalidatedRef.current(fresh);
      });
    });
    return () => {
      cancelled = true;
      cancelRevalidation();
    };
  }, [shouldRevalidateOnReturn, heldRequestKey]);

  return attachScrollElement;
}
