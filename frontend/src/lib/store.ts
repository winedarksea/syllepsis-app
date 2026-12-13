// Global app state via Zustand.

import { create } from 'zustand';
import type {
  BookInfo, CategoryListing, GraphMode, KanbanColorBy, NoteScreenMode, Priority, TimelineColorBy,
  TimelineDateField, TimelineGranularity,
} from '../types';

export type ClustersPreset = 'pillars' | 'communities' | 'density';
import type { Theme } from '../theme/themes';
import { DEFAULT_THEME_ID, themeById } from '../theme/themes';
import {
  migrateLegacyUnsortedBadgePreference, SIDEBAR_BADGES_HIDDEN_STORAGE_KEY,
} from './sidebarBadgePreferenceStorage';
import { browserStorage } from './browserStorage';
import {
  DEFAULT_KANBAN_PREFS, DEFAULT_KANBAN_PRIORITIES, readKanbanPrefs, writeKanbanPrefs, type KanbanPrefs,
} from './kanbanPreferences';
import { EMPTY_READING_TRAIL, trailAfterGoingBack, trailAfterOpeningNote, type ReadingTrail } from './readingTrail';
import type { SearchPassageLanding } from './searchPassageLanding';

export type View =
  | 'book' | 'unsorted' | 'category' | 'editor' | 'search' | 'graph'
  | 'diagnostics' | 'duplicate_review' | 'worlds' | 'privacy' | 'packs' | 'text_import' | 'stats' | 'style_cards'
  | 'trash' | 'settings';

export interface OpenEditorOptions {
  focusBody?: boolean;
  /** Previous/Next: replace the current note rather than add it to the reading trail. */
  keepReadingTrail?: boolean;
  /** Search "Open here": Read mode opens Find on this passage (editor/usePassageLanding). */
  passageLanding?: SearchPassageLanding;
}

export interface EditorFocusBodyRequest {
  noteId: string;
  token: number;
}

let nextEditorFocusBodyRequestToken = 1;

export type ThemePref = 'light' | 'dark' | 'system';

const THEME_PREF_KEY = 'syllepsis.themePref';
const THEME_ID_KEY = 'syllepsis.themeId';
const CUSTOM_THEMES_KEY = 'syllepsis.customThemes';
const EDITOR_FOCUS_KEY = 'syllepsis.editorFocusMode';
function readSystemTheme(): 'light' | 'dark' {
  return window.matchMedia?.('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

function readThemePref(): ThemePref {
  const stored = browserStorage()?.getItem(THEME_PREF_KEY);
  return stored === 'light' || stored === 'dark' || stored === 'system' ? stored : 'system';
}

function resolveTheme(pref: ThemePref): 'light' | 'dark' {
  return pref === 'system' ? readSystemTheme() : pref;
}

function readCustomThemes(): Theme[] {
  try {
    const raw = browserStorage()?.getItem(CUSTOM_THEMES_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? (parsed as Theme[]) : [];
  } catch {
    return [];
  }
}

function readThemeId(custom: Theme[]): string {
  const stored = browserStorage()?.getItem(THEME_ID_KEY);
  // Fall back to the default if the stored family was deleted or never existed.
  return stored && themeById(stored, custom) ? stored : DEFAULT_THEME_ID;
}

/** Every store field that belongs to one open book, at its "freshly opened" value. Kanban prefs
 * are persisted per book, so they are read back for `book` (defaults when `book` is null). */
function perBookStateForNewlyOpenedBook(book: BookInfo | null) {
  const kanbanPrefs = readKanbanPrefs(book);
  return {
    view: 'unsorted' as View,
    editingNoteId: null,
    editorFocusBodyRequest: null,
    commentaryFocusId: null,
    editingMode: 'read' as NoteScreenMode,
    readingTrail: EMPTY_READING_TRAIL,
    activeCategory: null,
    activeWorld: null,
    categories: [] as CategoryListing[],
    categoryNoteCounts: {} as Record<string, number>,
    unsortedCount: 0,
    sidebarSummaryLoaded: false,
    diagnosticsIssueCount: 0,
    kanbanSelectedCategories: kanbanPrefs.selectedCategories,
    kanbanSelectedPriorities: kanbanPrefs.selectedPriorities,
    kanbanShowNoStatus: kanbanPrefs.showNoStatus,
    kanbanColorBy: kanbanPrefs.colorBy,
  };
}

interface AppStore {
  // Book
  book: BookInfo | null;
  setBook: (b: BookInfo | null) => void;
  closeBook: () => void;

  // Active view
  view: View;
  setView: (v: View) => void;

  // Mobile/narrow-shell sidebar overlay open state. Driven by the in-flow menu button in
  // PageHeader (and the editor's floating toggle); the persistent desktop sidebar ignores it.
  sidebarOpen: boolean;
  setSidebarOpen: (open: boolean) => void;
  // Wide-screen persistent sidebar collapse state. Session-scoped so the app defaults to shown.
  desktopSidebarCollapsed: boolean;
  setDesktopSidebarCollapsed: (collapsed: boolean) => void;

  // Category selected in sidebar
  activeCategory: string | null;
  setActiveCategory: (name: string | null) => void;

  // World selected for the overlay view
  activeWorld: string | null;
  setActiveWorld: (id: string | null) => void;

  // Note open in the editor
  editingNoteId: string | null;
  editingMode: NoteScreenMode;
  /** Where Back goes: the list the editor was opened from, then notes followed from it (lib/readingTrail). */
  readingTrail: ReadingTrail;
  /** `focusBody` asks the editor to put the caret in the note body once it has loaded (new notes). */
  openEditor: (id: string, mode?: NoteScreenMode, options?: OpenEditorOptions) => void;
  /** Pending body-focus request from `openEditor(..., { focusBody: true })`; the editor clears it
   * with `consumeEditorFocusBodyRequest` once handled. `token` differs per request. */
  editorFocusBodyRequest: EditorFocusBodyRequest | null;
  consumeEditorFocusBodyRequest: (token: number) => void;
  /** Pending `passageLanding` from `openEditor`; the editor for `noteId` takes it at mount. */
  editorPassageLandingRequest: { noteId: string; landing: SearchPassageLanding } | null;
  openCommentary: (noteId: string, commentaryId?: string | null) => void;
  /** Back: the previous note on the reading trail, else the view the trail started from. */
  closeEditor: () => void;
  commentaryFocusId: string | null;
  clearCommentaryFocus: () => void;
  // Bumped to force a reload of the currently-open note (e.g. after Apply from job tray)
  noteReloadSignal: number;
  bumpNoteReload: () => void;
  // Bumped after each successful note save, so views that depend on a note's text (related notes)
  // refetch once the save has landed. `lastSavedNoteId` names the note that save was for.
  noteSavedRevision: number;
  lastSavedNoteId: string | null;
  bumpNoteSaved: (noteId: string) => void;
  // Bumped whenever an LLM job is enqueued. The job tray only polls while work is outstanding, so
  // it needs this cross-component nudge to start polling again after an idle period.
  llmJobSubmittedSignal: number;
  notifyLlmJobSubmitted: () => void;

  // Cached category list (refreshed when categories change)
  /** Every declared category; pickers filter with `categoriesForPickers`. */
  categories: CategoryListing[];
  setCategories: (cats: CategoryListing[]) => void;
  /** Category name → active notes in it or any subcategory (from the sidebar summary). */
  categoryNoteCounts: Record<string, number>;
  setCategoryNoteCounts: (counts: Record<string, number>) => void;

  // Unsorted count badge
  unsortedCount: number;
  setUnsortedCount: (n: number) => void;
  /** False until this book's first sidebar summary lands, so a 0 count is not taken as real. */
  sidebarSummaryLoaded: boolean;
  setSidebarSummaryLoaded: (loaded: boolean) => void;
  hideSidebarBadges: boolean;
  setHideSidebarBadges: (v: boolean) => void;

  // Distraction-free editor toggle (persisted). Collapses meta + secondary toolbar actions.
  editorFocusMode: boolean;
  setEditorFocusMode: (v: boolean) => void;

  // Diagnostics issue count (persisted per-book by Diagnostics view; 0 = clean/unknown)
  diagnosticsIssueCount: number;
  setDiagnosticsIssueCount: (n: number) => void;

  // Graph display preferences (session-scoped; intentionally not persisted).
  showAllGraphTitles: boolean;
  setShowAllGraphTitles: (show: boolean) => void;
  graphMode: GraphMode;
  setGraphMode: (mode: GraphMode) => void;
  graphSimilarityThreshold: number;
  setGraphSimilarityThreshold: (threshold: number) => void;
  graphAdvancedOpen: boolean;
  setGraphAdvancedOpen: (open: boolean) => void;
  graphAutomaticClusterDefaults: boolean;
  setGraphAutomaticClusterDefaults: (automatic: boolean) => void;
  graphPillarsNeighbors: number;
  setGraphPillarsNeighbors: (neighbors: number) => void;
  graphCommunitiesNeighbors: number;
  setGraphCommunitiesNeighbors: (neighbors: number) => void;
  graphDensityNeighbors: number;
  setGraphDensityNeighbors: (neighbors: number) => void;
  graphKmeansK: number;
  setGraphKmeansK: (clusters: number) => void;
  graphLouvainResolution: number;
  setGraphLouvainResolution: (resolution: number) => void;
  graphHdbscanMinClusterSize: number;
  setGraphHdbscanMinClusterSize: (size: number) => void;
  // Which clustering algorithm the "Clusters" top-level mode resolves to.
  clustersPreset: ClustersPreset;
  setClustersPreset: (preset: ClustersPreset) => void;
  // Timeline mode preferences.
  timelinePrimaryDate: TimelineDateField;
  setTimelinePrimaryDate: (field: TimelineDateField) => void;
  timelineFallbackDate: TimelineDateField | null;
  setTimelineFallbackDate: (field: TimelineDateField | null) => void;
  timelineRangeEndDate: TimelineDateField | null;
  setTimelineRangeEndDate: (field: TimelineDateField | null) => void;
  timelineGranularity: TimelineGranularity;
  setTimelineGranularity: (granularity: TimelineGranularity) => void;
  timelineColorBy: TimelineColorBy;
  setTimelineColorBy: (colorBy: TimelineColorBy) => void;
  showTimelinePriorRelationships: boolean;
  setShowTimelinePriorRelationships: (show: boolean) => void;
  showGraphPriorRelationships: boolean;
  setShowGraphPriorRelationships: (show: boolean) => void;
  kanbanSelectedCategories: string[];
  setKanbanSelectedCategories: (categories: string[]) => void;
  kanbanSelectedPriorities: Priority[];
  setKanbanSelectedPriorities: (priorities: Priority[]) => void;
  kanbanShowNoStatus: boolean;
  setKanbanShowNoStatus: (show: boolean) => void;
  kanbanColorBy: KanbanColorBy;
  setKanbanColorBy: (colorBy: KanbanColorBy) => void;

  // Fenced-code languages claimed by code-block-renderer plugins (lower-cased). Loaded once at
  // startup; the editor maps these languages to a rendered PluginBlockNode instead of plain code.
  pluginRenderLanguages: string[];
  setPluginRenderLanguages: (languages: string[]) => void;
  // True once list_plugins() has settled (success or error). Gates the Lexical editor mount so
  // InitBodyPlugin always fires with the final pluginRenderLanguages, avoiding a race condition.
  pluginsLoaded: boolean;
  setPluginsLoaded: (loaded: boolean) => void;

  // Theme: `themePref` is the light/dark/system choice (persisted); `theme` is the resolved mode
  // applied to the DOM. When the pref is 'system', `theme` tracks the OS color scheme.
  themePref: ThemePref;
  theme: 'light' | 'dark';
  setThemePref: (pref: ThemePref) => void;
  toggleTheme: () => void;
  // Re-resolve from the OS color scheme; a no-op unless the pref is 'system'.
  syncSystemTheme: () => void;

  // Theme family: `themeId` selects which palette (built-in or imported custom) is active; each
  // family carries its own light & dark token sets. `customThemes` are user-imported (persisted).
  themeId: string;
  customThemes: Theme[];
  setThemeId: (id: string) => void;
  addCustomTheme: (theme: Theme) => void;
  removeCustomTheme: (id: string) => void;
}

type KanbanPreferenceFields = Pick<
  AppStore, 'book' | 'kanbanSelectedCategories' | 'kanbanSelectedPriorities' | 'kanbanShowNoStatus' | 'kanbanColorBy'
>;

/** Applies `changes` over the current Kanban prefs, persists the whole set for the open book and
 * returns the store patch. */
function persistKanbanPrefs(state: KanbanPreferenceFields, changes: Partial<KanbanPrefs>) {
  const prefs: KanbanPrefs = {
    selectedCategories: state.kanbanSelectedCategories,
    selectedPriorities: state.kanbanSelectedPriorities,
    showNoStatus: state.kanbanShowNoStatus,
    colorBy: state.kanbanColorBy,
    ...changes,
  };
  writeKanbanPrefs(state.book, prefs);
  return {
    kanbanSelectedCategories: prefs.selectedCategories,
    kanbanSelectedPriorities: prefs.selectedPriorities,
    kanbanShowNoStatus: prefs.showNoStatus,
    kanbanColorBy: prefs.colorBy,
  };
}

// Runs before the first read so a user who hid the badges under the old key keeps that choice.
migrateLegacyUnsortedBadgePreference(browserStorage());

export const useStore = create<AppStore>((set) => ({
  book: null,
  // Opening a book always starts from a clean per-book slate, whether or not another book was
  // open: import-as-book swaps books without passing through closeBook, and stale per-book state
  // (active world, open note, category cache) would otherwise point at the previous book.
  setBook: (book) => {
    if (!book) {
      set({ book: null, ...perBookStateForNewlyOpenedBook(null) });
      return;
    }
    // Seed the diagnostics badge from the persisted count so it shows without visiting the view.
    const storedDiagnosticsIssueCount = parseInt(
      browserStorage()?.getItem(`syllepsis.diag.issueCount.${book.path}`) ?? '0',
      10,
    );
    set({
      book,
      ...perBookStateForNewlyOpenedBook(book),
      diagnosticsIssueCount: isNaN(storedDiagnosticsIssueCount) ? 0 : storedDiagnosticsIssueCount,
    });
  },
  // Return to the launch screen, clearing any per-book state so the next book opens clean.
  closeBook: () => set({ book: null, ...perBookStateForNewlyOpenedBook(null) }),

  view: 'unsorted',
  setView: (view) => set({ view }),

  sidebarOpen: false,
  setSidebarOpen: (sidebarOpen) => set({ sidebarOpen }),
  desktopSidebarCollapsed: false,
  setDesktopSidebarCollapsed: (desktopSidebarCollapsed) => set({ desktopSidebarCollapsed }),

  activeCategory: null,
  setActiveCategory: (activeCategory) => set({ activeCategory }),

  activeWorld: null,
  setActiveWorld: (activeWorld) => set({ activeWorld }),

  editingNoteId: null,
  editingMode: 'read',
  readingTrail: EMPTY_READING_TRAIL,
  openEditor: (id, mode = 'edit', options) =>
    set((state) => ({
      editingNoteId: id,
      editorFocusBodyRequest: options?.focusBody
        ? { noteId: id, token: nextEditorFocusBodyRequestToken++ }
        : null,
      editorPassageLandingRequest: options?.passageLanding ? { noteId: id, landing: options.passageLanding } : null,
      commentaryFocusId: null,
      editingMode: mode,
      readingTrail: trailAfterOpeningNote(state, id, options?.keepReadingTrail),
      view: 'editor',
    })),
  editorFocusBodyRequest: null,
  editorPassageLandingRequest: null,
  // Only the request it was given is cleared: a newer request raised meanwhile stays pending.
  consumeEditorFocusBodyRequest: (token) =>
    set((state) => (state.editorFocusBodyRequest?.token === token ? { editorFocusBodyRequest: null } : {})),
  openCommentary: (noteId, commentaryId = null) =>
    set((state) => ({
      editingNoteId: noteId,
      editorFocusBodyRequest: null,
      commentaryFocusId: commentaryId,
      editingMode: 'read',
      readingTrail: trailAfterOpeningNote(state, noteId),
      view: 'editor',
    })),
  closeEditor: () =>
    set((state) => {
      const { trail, destination } = trailAfterGoingBack(state.readingTrail, state.editingNoteId);
      const reopened = destination.kind === 'note' ? destination : null;
      return { // A reopened trail note keeps view 'editor'; the editor restores its scroll.
        editingNoteId: reopened?.noteId ?? null,
        editorFocusBodyRequest: null,
        commentaryFocusId: null,
        editingMode: reopened?.mode ?? 'read',
        readingTrail: trail,
        view: destination.kind === 'view' ? destination.view : 'editor',
      };
    }),
  commentaryFocusId: null,
  clearCommentaryFocus: () => set({ commentaryFocusId: null }),
  noteReloadSignal: 0,
  bumpNoteReload: () => set((s) => ({ noteReloadSignal: s.noteReloadSignal + 1 })),
  noteSavedRevision: 0,
  lastSavedNoteId: null,
  bumpNoteSaved: (noteId) => set((s) => ({ noteSavedRevision: s.noteSavedRevision + 1, lastSavedNoteId: noteId })),
  llmJobSubmittedSignal: 0,
  notifyLlmJobSubmitted: () => set((s) => ({ llmJobSubmittedSignal: s.llmJobSubmittedSignal + 1 })),

  categories: [],
  setCategories: (categories) => set({ categories }),
  categoryNoteCounts: {},
  setCategoryNoteCounts: (categoryNoteCounts) => set({ categoryNoteCounts }),

  unsortedCount: 0,
  setUnsortedCount: (unsortedCount) => set({ unsortedCount }),
  sidebarSummaryLoaded: false,
  setSidebarSummaryLoaded: (sidebarSummaryLoaded) => set({ sidebarSummaryLoaded }),
  hideSidebarBadges: browserStorage()?.getItem(SIDEBAR_BADGES_HIDDEN_STORAGE_KEY) === 'true',
  setHideSidebarBadges: (hideSidebarBadges) => {
    browserStorage()?.setItem(SIDEBAR_BADGES_HIDDEN_STORAGE_KEY, String(hideSidebarBadges));
    set({ hideSidebarBadges });
  },

  editorFocusMode: browserStorage()?.getItem(EDITOR_FOCUS_KEY) === 'true',
  setEditorFocusMode: (editorFocusMode) => {
    browserStorage()?.setItem(EDITOR_FOCUS_KEY, String(editorFocusMode));
    set({ editorFocusMode });
  },

  diagnosticsIssueCount: 0,
  setDiagnosticsIssueCount: (diagnosticsIssueCount) => set({ diagnosticsIssueCount }),

  showAllGraphTitles: false,
  setShowAllGraphTitles: (showAllGraphTitles) => set({ showAllGraphTitles }),
  graphMode: 'categories',
  setGraphMode: (graphMode) => set({ graphMode }),
  graphSimilarityThreshold: 0.35,
  setGraphSimilarityThreshold: (graphSimilarityThreshold) => set({ graphSimilarityThreshold }),
  graphAdvancedOpen: false,
  setGraphAdvancedOpen: (graphAdvancedOpen) => set({ graphAdvancedOpen }),
  graphAutomaticClusterDefaults: true,
  setGraphAutomaticClusterDefaults: (graphAutomaticClusterDefaults) =>
    set({ graphAutomaticClusterDefaults }),
  graphPillarsNeighbors: 50,
  setGraphPillarsNeighbors: (graphPillarsNeighbors) => set({ graphPillarsNeighbors }),
  graphCommunitiesNeighbors: 8,
  setGraphCommunitiesNeighbors: (graphCommunitiesNeighbors) => set({ graphCommunitiesNeighbors }),
  graphDensityNeighbors: 15,
  setGraphDensityNeighbors: (graphDensityNeighbors) => set({ graphDensityNeighbors }),
  graphKmeansK: 5,
  setGraphKmeansK: (graphKmeansK) => set({ graphKmeansK }),
  graphLouvainResolution: 1,
  setGraphLouvainResolution: (graphLouvainResolution) => set({ graphLouvainResolution }),
  graphHdbscanMinClusterSize: 5,
  setGraphHdbscanMinClusterSize: (graphHdbscanMinClusterSize) =>
    set({ graphHdbscanMinClusterSize }),
  clustersPreset: 'communities',
  setClustersPreset: (clustersPreset) => set({ clustersPreset }),
  timelinePrimaryDate: 'created',
  setTimelinePrimaryDate: (timelinePrimaryDate) => set({ timelinePrimaryDate }),
  timelineFallbackDate: 'created',
  setTimelineFallbackDate: (timelineFallbackDate) => set({ timelineFallbackDate }),
  timelineRangeEndDate: null,
  setTimelineRangeEndDate: (timelineRangeEndDate) => set({ timelineRangeEndDate }),
  timelineGranularity: 'auto',
  setTimelineGranularity: (timelineGranularity) => set({ timelineGranularity }),
  timelineColorBy: 'category',
  setTimelineColorBy: (timelineColorBy) => set({ timelineColorBy }),
  showTimelinePriorRelationships: false,
  setShowTimelinePriorRelationships: (showTimelinePriorRelationships) =>
    set({ showTimelinePriorRelationships }),
  showGraphPriorRelationships: true,
  setShowGraphPriorRelationships: (showGraphPriorRelationships) =>
    set({ showGraphPriorRelationships }),
  kanbanSelectedCategories: DEFAULT_KANBAN_PREFS.selectedCategories,
  setKanbanSelectedCategories: (selectedCategories) =>
    set((state) => persistKanbanPrefs(state, { selectedCategories })),
  kanbanSelectedPriorities: DEFAULT_KANBAN_PREFS.selectedPriorities,
  setKanbanSelectedPriorities: (selectedPriorities) =>
    set((state) => persistKanbanPrefs(state, {
      selectedPriorities: selectedPriorities.length ? selectedPriorities : DEFAULT_KANBAN_PRIORITIES,
    })),
  kanbanShowNoStatus: DEFAULT_KANBAN_PREFS.showNoStatus,
  setKanbanShowNoStatus: (showNoStatus) => set((state) => persistKanbanPrefs(state, { showNoStatus })),
  kanbanColorBy: DEFAULT_KANBAN_PREFS.colorBy,
  setKanbanColorBy: (colorBy) => set((state) => persistKanbanPrefs(state, { colorBy })),

  pluginRenderLanguages: [],
  setPluginRenderLanguages: (pluginRenderLanguages) => set({ pluginRenderLanguages }),
  pluginsLoaded: false,
  setPluginsLoaded: (pluginsLoaded) => set({ pluginsLoaded }),

  themePref: readThemePref(),
  theme: resolveTheme(readThemePref()),
  setThemePref: (themePref) => {
    browserStorage()?.setItem(THEME_PREF_KEY, themePref);
    set({ themePref, theme: resolveTheme(themePref) });
  },
  toggleTheme: () =>
    set((s) => {
      const next = s.theme === 'light' ? 'dark' : 'light';
      browserStorage()?.setItem(THEME_PREF_KEY, next);
      return { themePref: next, theme: next };
    }),
  syncSystemTheme: () =>
    set((s) => (s.themePref === 'system' ? { theme: readSystemTheme() } : {})),

  themeId: readThemeId(readCustomThemes()),
  customThemes: readCustomThemes(),
  setThemeId: (themeId) => {
    browserStorage()?.setItem(THEME_ID_KEY, themeId);
    set({ themeId });
  },
  addCustomTheme: (theme) =>
    set((s) => {
      // Replace any existing theme with the same id, then select the imported one.
      const customThemes = [...s.customThemes.filter((t) => t.id !== theme.id), theme];
      browserStorage()?.setItem(CUSTOM_THEMES_KEY, JSON.stringify(customThemes));
      browserStorage()?.setItem(THEME_ID_KEY, theme.id);
      return { customThemes, themeId: theme.id };
    }),
  removeCustomTheme: (id) =>
    set((s) => {
      const customThemes = s.customThemes.filter((t) => t.id !== id);
      browserStorage()?.setItem(CUSTOM_THEMES_KEY, JSON.stringify(customThemes));
      // If the deleted family was active, fall back to the default.
      const themeId = s.themeId === id ? DEFAULT_THEME_ID : s.themeId;
      browserStorage()?.setItem(THEME_ID_KEY, themeId);
      return { customThemes, themeId };
    }),
}));
