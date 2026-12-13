// When the workspace refetches sidebar data (categories, Notebox count) on a view change. Each
// refetch scans every note file, which takes seconds on a low-end phone.

import { api } from './api';
import { useStore, type View } from './store';

/** Views that leave the sidebar current when you leave them: they never change categories or
 *  which notes are sorted, or they refresh the sidebar themselves after their only write
 *  (Notebox: accepting a placement; Graph: Name this cluster). Leave a view out unless that is
 *  certain: a view missing here only costs a redundant refresh. (Worlds is out: importing an
 *  image there creates a note.) */
const VIEWS_THAT_LEAVE_SIDEBAR_DATA_CURRENT: ReadonlySet<View> = new Set<View>([
  'book', 'search', 'graph', 'stats', 'style_cards', 'diagnostics', 'unsorted',
]);

/** Refetch the sidebar's categories, their note counts and the Notebox count (one scan of
 *  every note file). */
export function refreshSidebarSummary(): void {
  // A summary that lands after a book switch describes the old book; drop it.
  const bookPathAtRequest = useStore.getState().book?.path ?? null;
  api.sidebarSummary()
    .then((summary) => {
      if ((useStore.getState().book?.path ?? null) !== bookPathAtRequest) return;
      const { setCategories, setCategoryNoteCounts, setUnsortedCount, setSidebarSummaryLoaded } =
        useStore.getState();
      setCategories(summary.categories);
      setCategoryNoteCounts(summary.category_note_counts);
      setUnsortedCount(summary.unsorted_note_count);
      setSidebarSummaryLoaded(true);
    })
    .catch(console.error);
}

/** `previousView` is null on the workspace's first render, which always fetches. Entering the
 *  editor can't have changed anything yet. Leaving it is decided by the workspace instead, from
 *  what happened during the visit (bookChangeMarks), so callers handle that case first. */
export function shouldRefreshSidebarOnViewChange(previousView: View | null, view: View): boolean {
  if (view === 'editor') return false;
  if (previousView === null) return true;
  return !VIEWS_THAT_LEAVE_SIDEBAR_DATA_CURRENT.has(previousView);
}
