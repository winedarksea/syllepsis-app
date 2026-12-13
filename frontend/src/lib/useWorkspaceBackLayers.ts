// The workspace's own Android Back layers: the phone navigation drawer (an overlay over whatever
// view is showing) and the per-session view history (beneath every page and overlay). With the
// drawer closed and no history left, neither is registered, so Back at the root leaves the app.

import { useCallback } from 'react';
import { useBackLayer } from './backLayers';
import { useStore } from './store';
import { goBackView, useViewHistoryRecording, useViewHistoryStore } from './viewHistory';

export function useWorkspaceBackLayers(): void {
  useViewHistoryRecording();
  const drawerOpen = useStore((state) => state.sidebarOpen);
  const closeDrawer = useCallback(() => useStore.getState().setSidebarOpen(false), []);
  useBackLayer(drawerOpen, closeDrawer);
  const viewHistoryAvailable = useViewHistoryStore((state) => state.entries.length > 0);
  useBackLayer(viewHistoryAvailable, goBackView, 'viewHistory');
}
