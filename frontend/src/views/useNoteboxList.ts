// The Notebox list: fetches the notes (active, plus archived/private when the filters ask), applies
// scope and filters, sorts by the persisted per-view sort preference, windows the rendered rows and
// holds its state across an editor visit. `orderedNotes` is the list the writer sees, top to bottom
// (all of it, not just the rendered window), which the editor walks with Previous/Next.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, LIST_BODY_PREVIEW_MAX_CHARS } from '../lib/api';
import { currentBookChangeMarks, runDeferredRevalidation } from '../lib/bookChangeMarks';
import { describeError, type DescribedError } from '../lib/describeError';
import { patchSavedNotesIntoList, peekHeldListView } from '../lib/heldListViewStore';
import { compareNotesBy } from '../lib/listSortOrder';
import { useListSortPreference } from '../lib/listSortPreferenceStore';
import { useStore } from '../lib/store';
import { useHeldListView } from '../lib/useHeldListView';
import type { NoteDto } from '../types';
import { importBatchShown, importBatchToResume } from './import-review/importReviewProgress';
import {
  readNoteboxImportBatchPreference, writeNoteboxImportBatchPreference,
} from './import-review/noteboxImportBatchPreference';
import { orderNotesByImportReviewGroup, withEachRepeatPairOnce, type PossibleRepeatsByNoteId } from './import-review/noteboxImportGroups';
import { useCategoryLabel } from './import-review/useCategoryLabel';
import { useImportBatchSummaries } from './import-review/useImportBatchSummaries';
import { noteAwaitsPlacement } from './noteboxNoteState';
import { unresolvedQuestionCountForImport, useOpenQuestions } from './open-questions/useOpenQuestions';
import { DEFAULT_NOTEBOX_FILTERS, type NoteboxFilters, type NoteboxScope } from './noteboxOptions';
import { readNoteboxScopePreference, writeNoteboxScopePreference } from './noteboxScopePreference';
import {
  clearNoteboxCategoryFocus, clearRequestedNoteboxScope, noteMatchesCategoryFocus, peekRequestedNoteboxScope,
  useFocusedNoteboxCategory,
} from './notebox/noteboxCategoryFocus';
import { noteMatchesNoteboxProvenance } from './notebox/noteboxProvenanceFilter';
import { useNoteboxSourceFilterRequest } from './notebox/noteboxSourceFilterRequest';
import { useNoteboxOftenOpened } from './useNoteboxOftenOpened';
import { useNoteboxOrphanSummary } from './useNoteboxOrphanSummary';

/** Rows rendered per reveal step; the sentinel below the list reveals the next step. */
export const NOTEBOX_WINDOW_SIZE = 30;
/** Share of the sentinel that must be visible before the next rows render. */
const NOTEBOX_SENTINEL_VISIBLE_THRESHOLD = 0.1;
/** The Notebox has one instance, so one held-view key. */
const NOTEBOX_HELD_KEY = 'notebox';

/** Why the list is empty, each with its own next step (see UnsortedQueue). */
export type NoteboxEmptyReason =
  | 'no-notes' | 'nothing-to-place' | 'no-uncategorized-notes' | 'no-imports' | 'import-sorted' | 'filters-exclude-all';

/** What the Notebox keeps while the editor is open, so Back shows it as it was left. Sort order is
 * not held: the persisted preference is its only source. */
interface HeldNoteboxState {
  notes: NoteDto[];
  scope: NoteboxScope;
  filters: NoteboxFilters;
  visibleCount: number;
  /** The import This import was showing (null: the one to resume). */
  importBatchId: string | null;
}

function mergeNotesById(...noteLists: NoteDto[][]): NoteDto[] {
  const notesById = new Map<string, NoteDto>();
  noteLists.flat().forEach((note) => notesById.set(note.id, note));
  return [...notesById.values()];
}

interface ListSetupState {
  /** The scope, filters and sort this state belongs to. */
  setupKey: string;
  visibleCount: number;
  /** Rows the writer gave a category, shown even if they have since left the scope or filter. */
  keptVisibleNoteIds: ReadonlySet<string>;
}

const NO_KEPT_NOTE_IDS: ReadonlySet<string> = new Set();

function noteIsInImportBatch(note: NoteDto, importBatchId: string | null): boolean {
  return importBatchId !== null && note.metadata.origin?.import_batch?.id === importBatchId;
}

function scopeMembership(scope: NoteboxScope, importBatchId: string | null): (note: NoteDto) => boolean {
  switch (scope) {
    case 'recent': return () => true;
    case 'to_place': return noteAwaitsPlacement;
    case 'uncategorized': return (note) => note.categories.length === 0;
    case 'this_import': return (note) => noteAwaitsPlacement(note) && noteIsInImportBatch(note, importBatchId);
  }
}

function notesInScope(
  notes: NoteDto[], scope: NoteboxScope, importBatchId: string | null, keptVisibleNoteIds: ReadonlySet<string>,
): NoteDto[] {
  if (scope === 'recent') return notes;
  const belongsToScope = scopeMembership(scope, importBatchId);
  return notes.filter((note) => belongsToScope(note) || keptVisibleNoteIds.has(note.id));
}

const EMPTY_SCOPE_REASONS: Record<Exclude<NoteboxScope, 'recent'>, NoteboxEmptyReason> = {
  to_place: 'nothing-to-place',
  uncategorized: 'no-uncategorized-notes',
  this_import: 'import-sorted',
};

function emptyReasonFor(
  allNotes: NoteDto[], scopedNotes: NoteDto[], scope: NoteboxScope, importBatchId: string | null,
): NoteboxEmptyReason {
  if (scope === 'this_import' && importBatchId === null) return 'no-imports';
  if (allNotes.length === 0) return 'no-notes';
  if (scopedNotes.length > 0 || scope === 'recent') return 'filters-exclude-all';
  return EMPTY_SCOPE_REASONS[scope];
}


export function useNoteboxList() {
  const setUnsortedCount = useStore((state) => state.setUnsortedCount);
  // Read once on mount; `useHeldListView` below holds the latest state again on unmount.
  const [heldAtMount] = useState(() => peekHeldListView<HeldNoteboxState>(
    'unsorted', NOTEBOX_HELD_KEY, useStore.getState().book?.path ?? null,
  ));
  const [notes, setNotes] = useState<NoteDto[]>(() => (
    heldAtMount
      ? patchSavedNotesIntoList(heldAtMount.state.notes, heldAtMount.savedNotes, LIST_BODY_PREVIEW_MAX_CHARS)
      : []
  ));
  const [loading, setLoading] = useState(heldAtMount === null);
  const [error, setError] = useState<DescribedError | null>(null);
  // Back from the editor keeps the held scope; otherwise the scope this book was last left on.
  // A request from Book View ▸ Arrange ("n unplaced notes tagged #x") wins over both.
  const [scope, setScopeState] = useState<NoteboxScope>(
    () => peekRequestedNoteboxScope() ?? heldAtMount?.state.scope ?? readNoteboxScopePreference(useStore.getState().book),
  );
  useEffect(() => clearRequestedNoteboxScope(), []);
  const focusedCategory = useFocusedNoteboxCategory();
  const setScope = useCallback((nextScope: NoteboxScope) => {
    setScopeState(nextScope);
    writeNoteboxScopePreference(useStore.getState().book, nextScope);
  }, []);
  const [chosenImportBatchId, setChosenImportBatchId] = useState<string | null>(
    () => heldAtMount?.state.importBatchId ?? readNoteboxImportBatchPreference(useStore.getState().book),
  );
  const chooseImportBatch = useCallback((batchId: string) => {
    setChosenImportBatchId(batchId);
    writeNoteboxImportBatchPreference(useStore.getState().book, batchId);
  }, []);
  const [filters, setFilters] = useState<NoteboxFilters>(heldAtMount?.state.filters ?? DEFAULT_NOTEBOX_FILTERS);
  // Held by the list, not the header, because the orphan count it feeds is read only while open.
  const [filtersSheetOpen, setFiltersSheetOpen] = useState(false);
  const [sortOrder, setSortOrder] = useListSortPreference('notebox');
  useNoteboxSourceFilterRequest(setFilters, setScopeState);
  const { includeArchived, includePrivate, classification, provenance, fromSource, orphansOnly, oftenOpenedOnly } = filters;

  // State that belongs to one list setup (scope, filters, sort): the rendered window and the rows
  // kept on screen after the writer gave them a category. Stored with the setup it belongs to and reset
  // during render when the setup changes, so the first render after a change already uses it.
  const listSetupKey = JSON.stringify([scope, filters, sortOrder, focusedCategory, chosenImportBatchId]);
  const [storedListSetupState, setListSetupState] = useState<ListSetupState>(() => ({
    setupKey: listSetupKey,
    visibleCount: heldAtMount?.state.visibleCount ?? NOTEBOX_WINDOW_SIZE,
    keptVisibleNoteIds: NO_KEPT_NOTE_IDS,
  }));
  let listSetupState = storedListSetupState;
  if (listSetupState.setupKey !== listSetupKey) {
    listSetupState = { setupKey: listSetupKey, visibleCount: NOTEBOX_WINDOW_SIZE, keptVisibleNoteIds: NO_KEPT_NOTE_IDS };
    setListSetupState(listSetupState);
  }
  const { visibleCount, keptVisibleNoteIds } = listSetupState;

  const { attachScrollElement, recordShownStateFreshAsOf } = useHeldListView<HeldNoteboxState>({
    view: 'unsorted',
    key: NOTEBOX_HELD_KEY,
    snapshot: { notes, scope, filters, visibleCount, importBatchId: chosenImportBatchId },
    ready: !loading && error === null,
  });

  // Latest-request guard: StrictMode double-runs the mount effect, so two refreshes can be in
  // flight at once. Only the most recent may write state, so a slow older response cannot
  // overwrite the visibility set the user actually selected.
  const latestRefreshIdRef = useRef(0);
  // `keepShownItems`: a background revalidation leaves the list (and its scroll) on screen.
  const refresh = useCallback((options?: { keepShownItems?: boolean }) => {
    const refreshId = latestRefreshIdRef.current + 1;
    latestRefreshIdRef.current = refreshId;
    const isSuperseded = () => refreshId !== latestRefreshIdRef.current;
    const marksAtStart = currentBookChangeMarks();
    if (!options?.keepShownItems) setLoading(true);
    setError(null);
    // Rows show only a short slice of each body, so bodies arrive as previews.
    Promise.all([
      api.listNotePreviews('active'),
      includeArchived ? api.listNotePreviews('archived') : Promise.resolve([]),
      includePrivate ? api.listNotePreviews('hidden') : Promise.resolve([]),
    ])
      .then(([activeNotes, archivedNotes, privateNotes]) => {
        if (isSuperseded()) return;
        recordShownStateFreshAsOf(marksAtStart);
        setNotes(mergeNotesById(activeNotes, archivedNotes, privateNotes));
        // Fresh data: kept rows now show only if they still belong to the scope.
        setListSetupState((state) => (
          state.keptVisibleNoteIds.size === 0 ? state : { ...state, keptVisibleNoteIds: NO_KEPT_NOTE_IDS }
        ));
        // `unsorted_notes` is exactly the active list minus in-book and reference-only notes;
        // counting here saves a second scan of every note file.
        setUnsortedCount(activeNotes.filter(noteAwaitsPlacement).length);
      })
      .catch((e) => {
        if (!isSuperseded()) setError(describeError(e));
      })
      .finally(() => {
        if (!isSuperseded()) setLoading(false);
      });
  }, [includeArchived, includePrivate, recordShownStateFreshAsOf, setUnsortedCount]);

  // Back from the editor shows the held list at once. Nothing changed meanwhile: no refetch.
  // Otherwise the saved notes are already patched in and the full list is revalidated once idle
  // (cancelled if a note is opened first). Later filter changes refetch as usual.
  const refreshAtMountRef = useRef(refresh);
  useEffect(() => {
    if (heldAtMount && refresh === refreshAtMountRef.current) {
      return heldAtMount.changed ? runDeferredRevalidation(() => refresh({ keepShownItems: true })) : undefined;
    }
    refresh();
  }, [heldAtMount, refresh]);

  // In This import the progress is read again after every change to the list, so the counts follow
  // each write. Other scopes only need to know whether any import exists (the scope chip), so they
  // skip the whole-book read per placement; switching to This import reads it fresh.
  const importBatchRevision = scope === 'this_import' ? notes : scope;
  const importBatchSummaries = useImportBatchSummaries(importBatchRevision, !loading);
  const shownImportBatch = importBatchShown(importBatchSummaries.batches, chosenImportBatchId);
  const shownImportBatchId = shownImportBatch?.id ?? null;
  // The review line names the shown import here and the one to resume in other scopes.
  const { questions: openQuestions } = useOpenQuestions(importBatchRevision, importBatchSummaries.batches.length > 0);
  const importNamedInReviewLineId = scope === 'this_import'
    ? shownImportBatchId
    : importBatchToResume(importBatchSummaries.batches)?.id ?? null;
  const unresolvedQuestionCount = useMemo(
    () => unresolvedQuestionCountForImport(openQuestions, notes, importNamedInReviewLineId),
    [openQuestions, notes, importNamedInReviewLineId],
  );
  const possibleRepeats = useMemo<PossibleRepeatsByNoteId>(
    () => new Map(shownImportBatch?.possible_repeats.map((repeat) => [repeat.note_id, repeat])),
    [shownImportBatch],
  );
  const categoryLabel = useCategoryLabel();
  const orphanSummaryRequested = filtersSheetOpen || orphansOnly;
  const orphanState = useNoteboxOrphanSummary(includeArchived, includePrivate, notes, orphanSummaryRequested);
  const orphanNoteIds = useMemo<ReadonlySet<string>>(
    () => new Set(orphanState.summary?.note_ids ?? []),
    [orphanState.summary],
  );
  const oftenOpenedState = useNoteboxOftenOpened(notes, filtersSheetOpen || oftenOpenedOnly);
  const oftenOpenedNoteIds = useMemo<ReadonlySet<string>>(
    () => new Set(oftenOpenedState.summary?.note_ids ?? []),
    [oftenOpenedState.summary],
  );
  const scopedNotes = useMemo(
    () => notesInScope(notes, scope, shownImportBatchId, keptVisibleNoteIds),
    [notes, scope, shownImportBatchId, keptVisibleNoteIds],
  );
  // The Filters option counts what the orphan filter would show in this scope. Core's summary
  // covers every scope, so it is intersected with the notes the scope holds.
  const orphanCountInScope = useMemo<number | null>(() => (
    orphanState.summary === null
      ? null
      : scopedNotes.reduce((count, note) => count + Number(orphanNoteIds.has(note.id)), 0)
  ), [orphanState.summary, scopedNotes, orphanNoteIds]);
  const orderedNotes = useMemo(() => {
    const filtered = scopedNotes.filter((note) => keptVisibleNoteIds.has(note.id) || (
      (classification === 'all' || note.metadata.classification.kind === classification)
      && noteMatchesCategoryFocus(note, focusedCategory)
      && noteMatchesNoteboxProvenance(note, { provenance, fromSource })
      && (!orphansOnly || orphanNoteIds.has(note.id))
      && (!oftenOpenedOnly || oftenOpenedNoteIds.has(note.id))
    ));
    const sorted = [...filtered].sort(compareNotesBy(sortOrder));
    return scope === 'this_import'
      ? orderNotesByImportReviewGroup(withEachRepeatPairOnce(sorted, possibleRepeats), possibleRepeats, categoryLabel)
      : sorted;
  }, [
    scopedNotes, classification, focusedCategory, provenance, fromSource, orphansOnly, orphanNoteIds,
    oftenOpenedOnly, oftenOpenedNoteIds, sortOrder,
    keptVisibleNoteIds, scope, possibleRepeats, categoryLabel,
  ]);
  // A filter whose ids come from core waits for them: without them no note can match, which would
  // read as "none".
  const filterIdsWaiting = (orphansOnly && orphanState.summary === null && orphanState.error === null)
    || (oftenOpenedOnly && oftenOpenedState.summary === null && oftenOpenedState.error === null);
  const filterIdsError = (orphansOnly ? orphanState.error : null)
    ?? (oftenOpenedOnly ? oftenOpenedState.error : null);
  // This import waits for the batch list before it can say there are no imports.
  const importScopeWaiting = scope === 'this_import' && !importBatchSummaries.loaded;
  // A failed batch read with no batch to show is an error, not "No imports to review": saying the
  // imports are gone would send the writer to import their notes again.
  const importScopeError = scope === 'this_import' && shownImportBatch === null
    ? importBatchSummaries.error
    : null;
  const emptyReason = orderedNotes.length === 0 && !importScopeWaiting && importScopeError === null
    ? emptyReasonFor(notes, scopedNotes, scope, shownImportBatchId)
    : null;

  // Windowed reveal (same pattern as SearchView). A callback ref, so the observer follows the
  // sentinel when the list re-mounts (after a reload or an empty state).
  const [sentinelElement, setSentinelElement] = useState<HTMLDivElement | null>(null);
  const hasMoreRows = visibleCount < orderedNotes.length;
  useEffect(() => {
    if (!hasMoreRows || !sentinelElement) return;
    const observer = new IntersectionObserver((entries) => {
      if (entries[0].isIntersecting) {
        setListSetupState((state) => (state.setupKey !== listSetupKey ? state : {
          ...state, visibleCount: Math.min(state.visibleCount + NOTEBOX_WINDOW_SIZE, orderedNotes.length),
        }));
      }
    }, { threshold: NOTEBOX_SENTINEL_VISIBLE_THRESHOLD });
    observer.observe(sentinelElement);
    return () => observer.disconnect();
  }, [hasMoreRows, listSetupKey, orderedNotes.length, sentinelElement, visibleCount]);
  const shownNotes = useMemo(() => orderedNotes.slice(0, visibleCount), [orderedNotes, visibleCount]);

  /** Adopt a note the Notebox itself wrote (placed, or given a category). `keepRowVisible` keeps
   * its row on screen until the scope, filters or sort change or the list is read again, so a row
   * never vanishes under the writer's hand mid-action (Add category in Uncategorized). A placed
   * note is left to the scope: getting it into the book finishes it, so it leaves To place. */
  const replaceNote = useCallback((updated: NoteDto, options?: { keepRowVisible?: boolean }) => {
    setNotes((previous) => previous.map((note) => (note.id === updated.id ? updated : note)));
    if (!options?.keepRowVisible) return;
    setListSetupState((state) => (
      state.keptVisibleNoteIds.has(updated.id)
        ? state
        : { ...state, keptVisibleNoteIds: new Set([...state.keptVisibleNoteIds, updated.id]) }
    ));
  }, []);
  /** Drop notes the Notebox itself moved out of the active list (trashed). */
  const removeNotes = useCallback((removedNoteIds: ReadonlySet<string>) => {
    setNotes((previous) => previous.filter((note) => !removedNoteIds.has(note.id)));
  }, []);
  const resetFilters = useCallback(() => {
    setFilters(DEFAULT_NOTEBOX_FILTERS);
    clearNoteboxCategoryFocus();
  }, []);
  /** Read the list again, keeping the shown rows until it arrives (after an Undo). */
  const reloadKeepingRows = useCallback(() => refresh({ keepShownItems: true }), [refresh]);

  return {
    loading: loading || importScopeWaiting || filterIdsWaiting,
    error: error ?? importScopeError ?? filterIdsError,
    scope,
    setScope,
    /** Names the current scope, filters and sort; changes when any of them does. */
    listSetupKey,
    filters,
    setFilters,
    resetFilters,
    /** Only notes tagged with this category are listed (set from Book View ▸ Arrange). */
    focusedCategory,
    sortOrder,
    setSortOrder,
    /** Orphans among the current scope's notes, the Filters option's count (null until read). */
    orphanCountInScope,
    /** The "often opened" rule core applied, for the Filters option's label (null until read). */
    oftenOpenedRule: oftenOpenedState.summary,
    /** Whether the Filters sheet is open (it reads the orphan count only while open). */
    filtersSheetOpen,
    setFiltersSheetOpen,
    /** Every note that matches scope and filters, in display order. */
    orderedNotes,
    /** The rendered window of `orderedNotes`. */
    shownNotes,
    hasMoreRows,
    /** Callback ref for the element below the last rendered row. */
    attachSentinel: setSentinelElement,
    attachScrollElement,
    emptyReason,
    replaceNote,
    removeNotes,
    reloadKeepingRows,
    importReview: {
      batches: importBatchSummaries.batches,
      shownBatch: shownImportBatch,
      possibleRepeats,
      unresolvedQuestionCount,
      categoryLabel,
      chooseBatch: chooseImportBatch,
    },
  };
}
