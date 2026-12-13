// The workspace's own Android Back layers: the phone navigation drawer (an overlay over whatever
// view is showing) and the per-session view history (beneath every page and overlay). With the
// drawer closed and no live history left (deleted categories do not count), neither is registered, so Back at the root leaves the app.

import { useCallback } from 'react';
import { useBackLayer } from './backLayers';
import { useStore } from './store';
import { goBackView, hasLiveViewHistoryEntry, useViewHistoryRecording, useViewHistoryStore } from './viewHistory';

export function useWorkspaceBackLayers(): void {
  useViewHistoryRecording();
  const drawerOpen = useStore((state) => state.sidebarOpen);
  const closeDrawer = useCallback(() => useStore.getState().setSidebarOpen(false), []);
  useBackLayer(drawerOpen, closeDrawer);
  // Subscribed to both stores: deleting the last live entry's category must release Back too.
  const viewHistoryEntries = useViewHistoryStore((state) => state.entries);
  const categories = useStore((state) => state.categories);
  const viewHistoryAvailable = hasLiveViewHistoryEntry(viewHistoryEntries, categories);
  useBackLayer(viewHistoryAvailable, goBackView, 'viewHistory');
}
