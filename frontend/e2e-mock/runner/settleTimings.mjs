// Named settle waits shared by the runner and scenarios, so a slow machine is tuned in one place.
// Each wait lets a transition or debounced effect finish before a screenshot or a check; checks
// that need a specific element still wait for it explicitly.
export const SETTLE_TIMINGS_MILLISECONDS = Object.freeze({
  // Route change plus the view's first data fetch through the mocked IPC.
  afterNavigation: 900,
  // Menus, drawers and tab switches open with a short CSS transition.
  afterMenu: 300,
  // A sort or scroll re-renders a list in place.
  afterListReflow: 400,
  // Side panels (related notes, commentary) fetch and slide in.
  afterPanelToggle: 500,
  // A dialog that loads its targets on open.
  afterDialogLoad: 800,
  // The placement preview strip refreshes after a target is picked.
  afterPreviewRefresh: 600,
  // The editor's autosave debounce plus one save round trip.
  afterAutosave: 2200,
});
