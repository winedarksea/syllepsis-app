// Whether the sidebar's Tools group is collapsed, remembered per device (not per book).

import { browserStorage } from './browserStorage';

export const SIDEBAR_TOOLS_COLLAPSED_STORAGE_KEY = 'syllepsis.sidebar.toolsCollapsed';

/** Expanded unless the user collapsed it before (or storage is unavailable). */
export function readSidebarToolsCollapsed(): boolean {
  return browserStorage()?.getItem(SIDEBAR_TOOLS_COLLAPSED_STORAGE_KEY) === 'true';
}

export function writeSidebarToolsCollapsed(collapsed: boolean): void {
  try {
    browserStorage()?.setItem(SIDEBAR_TOOLS_COLLAPSED_STORAGE_KEY, String(collapsed));
  } catch {
    // Quota or privacy-mode refusal: the toggle still works for this session.
  }
}
