// Notebox — review surface showing unsorted notes by default.
// The sidebar badge always reflects the unsorted-only count regardless of the filter.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, LIST_BODY_PREVIEW_MAX_CHARS } from '../lib/api';
import { currentBookChangeMarks, runDeferredRevalidation } from '../lib/bookChangeMarks';
import { noteStructureMayHaveChanged } from '../lib/bookOrderStore';
import { patchSavedNotesIntoList, peekHeldListView } from '../lib/heldListViewStore';
import { useHeldListView } from '../lib/useHeldListView';
import { useStore } from '../lib/store';
import { refreshSidebarSummary } from '../lib/sidebarRefresh';
import { NoteboxRow } from './NoteboxRow';
import { usePlacementSuggestions } from './usePlacementSuggestions';
import { useNoteboxBadges } from './useNoteboxBadges';
import { NoteboxHeader } from './NoteboxHeader';
import {
  noteDateValue, type NoteboxClassification, type NoteboxScope, type NoteboxSortDirection,
} from './noteboxOptions';
import type { NoteDto, TimelineDateField } from '../types';
import { DescribedErrorMessage } from '../components/DescribedErrorMessage';
import { describeError, type DescribedError } from '../lib/describeError';
import './UnsortedQueue.css';

const WINDOW_SIZE = 30;

/** The Notebox has one instance, so one held-view key. */
const NOTEBOX_HELD_KEY = 'notebox';

function peekHeldNotebox() {
  return peekHeldListView<HeldNoteboxState>('unsorted', NOTEBOX_HELD_KEY, useStore.getState().book?.path ?? null);
}

function noteSortKey(note: NoteDto, field: TimelineDateField): number | null {
  const raw = noteDateValue(note, field);
  if (!raw) return null;
  const parsed = Date.parse(raw);
  return Number.isNaN(parsed) ? null : parsed;
}

function mergeNotesById(primaryNotes: NoteDto[], secondaryNotes: NoteDto[]): NoteDto[] {
  const notesById = new Map<string, NoteDto>();
  [...primaryNotes, ...secondaryNotes].forEach((note) => notesById.set(note.id, note));
  return [...notesById.values()];
}

/** What the Notebox keeps while the editor is open, so Back shows it as it was left. */
interface HeldNoteboxState {
  notes: NoteDto[];
  filterMode: NoteboxScope;
  includeArchived: boolean;
  includePrivate: boolean;
  sortField: TimelineDateField;
  sortDir: NoteboxSortDirection;
  classificationFilter: NoteboxClassification;
  visibleCount: number;
}

export function UnsortedQueue() {
  const { openEditor, setUnsortedCount } = useStore();
  // Read once on mount; `useHeldListView` below holds the latest state again on unmount.
  const [heldAtMount] = useState(() => peekHeldNotebox());
  const [notes, setNotes] = useState<NoteDto[]>(() => (
    heldAtMount
      ? patchSavedNotesIntoList(heldAtMount.state.notes, heldAtMount.savedNotes, LIST_BODY_PREVIEW_MAX_CHARS)
      : []
  ));
  const [loading, setLoading] = useState(heldAtMount === null);
  const [error, setError] = useState<DescribedError | null>(null);
  const [filterMode, setFilterMode] = useState<NoteboxScope>(heldAtMount?.state.filterMode ?? 'unsorted');
  const [includeArchived, setIncludeArchived] = useState(heldAtMount?.state.includeArchived ?? false);
  const [includePrivate, setIncludePrivate] = useState(heldAtMount?.state.includePrivate ?? false);
  const [sortField, setSortField] = useState<TimelineDateField>(heldAtMount?.state.sortField ?? 'updated');
  const [sortDir, setSortDir] = useState<NoteboxSortDirection>(heldAtMount?.state.sortDir ?? 'desc');
  const [classificationFilter, setClassificationFilter] = useState<NoteboxClassification>(
    heldAtMount?.state.classificationFilter ?? 'all',
  );
  const [placementWarnings, setPlacementWarnings] = useState<string[]>([]);

  // Windowing: the full note list can be large, so only the first `visibleCount` cards render,
  // growing by WINDOW_SIZE as the sentinel scrolls into view (same pattern as SearchView).
  const [visibleCount, setVisibleCount] = useState(heldAtMount?.state.visibleCount ?? WINDOW_SIZE);
  const sentinelRef = useRef<HTMLDivElement | null>(null);
  const observerRef = useRef<IntersectionObserver | null>(null);

  const { attachScrollElement, recordShownStateFreshAsOf } = useHeldListView<HeldNoteboxState>({
    view: 'unsorted',
    key: NOTEBOX_HELD_KEY,
    snapshot: {
      notes, filterMode, includeArchived, includePrivate, sortField, sortDir, classificationFilter, visibleCount,
    },
    ready: !loading && error === null,
  });

  // Latest-request guard: StrictMode double-runs the mount effect, so two refreshes can be in
  // flight at once. Only the most recent refresh may write state, so a slow older response
  // cannot overwrite the visibility set the user actually selected.
  const latestRefreshIdRef = useRef(0);
  // `keepShownItems`: a background revalidation leaves the list on screen (and its scroll) while
  // it reads, instead of swapping in the loading state.
  const refresh = useCallback((options?: { keepShownItems?: boolean }) => {
    const refreshId = latestRefreshIdRef.current + 1;
    latestRefreshIdRef.current = refreshId;
    const isSuperseded = () => refreshId !== latestRefreshIdRef.current;
    const marksAtStart = currentBookChangeMarks();
    if (!options?.keepShownItems) setLoading(true);
    setError(null);
    // Cards show only a short slice of each body, so bodies arrive as previews.
    const archivedNotesPromise = includeArchived ? api.listNotePreviews('archived') : Promise.resolve([]);
    const privateNotesPromise = includePrivate ? api.listNotePreviews('hidden') : Promise.resolve([]);
    Promise.all([api.listNotePreviews('active'), archivedNotesPromise, privateNotesPromise])
      .then(([activeNotes, archivedNotes, privateNotes]) => {
        if (isSuperseded()) return;
        recordShownStateFreshAsOf(marksAtStart);
        setNotes(mergeNotesById(mergeNotesById(activeNotes, archivedNotes), privateNotes));
        // `unsorted_notes` is exactly the active list minus sorted notes; counting here saves a
        // second scan of every note file.
        setUnsortedCount(activeNotes.filter((note) => !note.sorted).length);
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

  const sortedNotes = useMemo(() => {
    const direction = sortDir === 'asc' ? 1 : -1;
    const modeFiltered = filterMode === 'unsorted'
      ? notes.filter((n) => !n.sorted)
      : filterMode === 'uncategorized'
      ? notes.filter((n) => n.categories.length === 0)
      : notes;
    const sorted = [...modeFiltered].sort((a, b) => {
      const ka = noteSortKey(a, sortField);
      const kb = noteSortKey(b, sortField);
      if (ka === null && kb === null) return 0;
      if (ka === null) return 1;
      if (kb === null) return -1;
      return (ka - kb) * direction;
    });
    return classificationFilter === 'all'
      ? sorted
      : sorted.filter((n) => n.metadata.classification.kind === classificationFilter);
  }, [notes, filterMode, sortField, sortDir, classificationFilter]);

  // Reset the window when the user changes which notes are shown or their order. A data refresh
  // (including the revalidation after Back) keeps it, so the list does not jump to the top.
  const listSetupKey = [filterMode, sortField, sortDir, classificationFilter, includeArchived, includePrivate].join('|');
  const listSetupKeyRef = useRef(listSetupKey);
  useEffect(() => {
    if (listSetupKeyRef.current === listSetupKey) return;
    listSetupKeyRef.current = listSetupKey;
    setVisibleCount(WINDOW_SIZE);
  }, [listSetupKey]);

  // IntersectionObserver for windowed reveal (same pattern as SearchView).
  useEffect(() => {
    if (observerRef.current) observerRef.current.disconnect();
    if (visibleCount >= sortedNotes.length) return;
    observerRef.current = new IntersectionObserver(
      (entries) => {
        if (entries[0].isIntersecting) {
          setVisibleCount((c) => Math.min(c + WINDOW_SIZE, sortedNotes.length));
        }
      },
      { threshold: 0.1 },
    );
    if (sentinelRef.current) observerRef.current.observe(sentinelRef.current);
    return () => observerRef.current?.disconnect();
  }, [sortedNotes, visibleCount]);

  const shownNotes = useMemo(() => sortedNotes.slice(0, visibleCount), [sortedNotes, visibleCount]);
  const { suggestionsByNoteId, forgetSuggestion } = usePlacementSuggestions(shownNotes);
  const { badgesByNoteId, badgeConfig } = useNoteboxBadges(shownNotes);

  // An accepted suggestion sorts the note (it leaves the Unsorted list and the badge count) and
  // may tag it with a new category. This is the Notebox's only write, and the workspace relies
  // on it refreshing the sidebar (sidebarRefresh.ts skips the refresh on leaving the Notebox).
  const handleSuggestionAccepted = useCallback((updated: NoteDto, notices: string[]) => {
    setNotes((previous) => previous.map((note) => (note.id === updated.id ? updated : note)));
    forgetSuggestion(updated.id);
    setPlacementWarnings(notices);
    refreshSidebarSummary();
    // A placed note joins the book order.
    noteStructureMayHaveChanged();
  }, [forgetSuggestion]);

  return (
    <div className="uq-root">
      <NoteboxHeader
        scope={filterMode}
        onScopeChange={setFilterMode}
        classification={classificationFilter}
        onClassificationChange={setClassificationFilter}
        includeArchived={includeArchived}
        onIncludeArchivedChange={setIncludeArchived}
        includePrivate={includePrivate}
        onIncludePrivateChange={setIncludePrivate}
        sortField={sortField}
        onSortFieldChange={setSortField}
        sortDirection={sortDir}
        onSortDirectionChange={setSortDir}
      />

      {placementWarnings.map((warning) => (
        <p key={warning} className="uq-card-suggestion-note" role="status">{warning}</p>
      ))}
      {loading ? (
        <div className="uq-state" role="status">Loading…</div>
      ) : error !== null ? (
        <DescribedErrorMessage className="uq-state uq-error" error={error} />
      ) : sortedNotes.length === 0 ? (
        <div className="uq-empty">
          {classificationFilter !== 'all' ? (
            <p>No notes match this classification.</p>
          ) : (
            <>
              {filterMode === 'unsorted' && <p>All caught up! Every note has been organized.</p>}
              {filterMode === 'all' && <p>No notes to show.</p>}
              {filterMode === 'uncategorized' && <p>No uncategorized notes. All notes have at least one category.</p>}
            </>
          )}
        </div>
      ) : (
        <div className="uq-list" ref={attachScrollElement}>
          <ul className="uq-rows" role="list" aria-label="Notes">
            {shownNotes.map((note) => (
              <NoteboxRow
                key={note.id}
                note={note}
                sortField={sortField}
                suggestion={suggestionsByNoteId.get(note.id)}
                badges={badgeConfig?.enabled ? badgesByNoteId.get(note.id) : undefined}
                badgeThresholds={badgeConfig}
                onOpen={openEditor}
                onSuggestionAccepted={handleSuggestionAccepted}
              />
            ))}
          </ul>
          {/* Intersection sentinel for windowed reveal */}
          {visibleCount < sortedNotes.length && (
            <div ref={sentinelRef} className="uq-sentinel" aria-hidden="true" />
          )}
        </div>
      )}
    </div>
  );
}
