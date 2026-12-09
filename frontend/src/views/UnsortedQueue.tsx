// Notebox — review surface showing unsorted notes by default, with an "All notes" toggle.
// The sidebar badge always reflects the unsorted-only count regardless of the filter.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, LIST_BODY_PREVIEW_MAX_CHARS } from '../lib/api';
import { currentBookChangeMarks, runDeferredRevalidation } from '../lib/bookChangeMarks';
import { noteStructureMayHaveChanged } from '../lib/bookOrderStore';
import { patchSavedNotesIntoList, peekHeldListView } from '../lib/heldListViewStore';
import { useHeldListView } from '../lib/useHeldListView';
import { displayTitle } from '../lib/utils';
import { useStore } from '../lib/store';
import { refreshSidebarSummary } from '../lib/sidebarRefresh';
import { Icon } from '../components/Icon';
import { PageHeader } from '../components/PageHeader';
import { HiddenByCategoryBadge } from '../components/HiddenByCategoryBadge';
import { PlacementSuggestionLine } from './PlacementSuggestionLine';
import { usePlacementSuggestions } from './usePlacementSuggestions';
import type { ClassificationKind, NoteDto, TimelineDateField } from '../types';
import './UnsortedQueue.css';

const SORT_FIELDS: { id: TimelineDateField; label: string }[] = [
  { id: 'created', label: 'Created' },
  { id: 'updated', label: 'Updated' },
  { id: 'scheduled', label: 'Scheduled' },
  { id: 'started', label: 'Started' },
  { id: 'due', label: 'Due' },
  { id: 'completed', label: 'Completed' },
];

type FilterMode = 'unsorted' | 'all' | 'uncategorized';

const WINDOW_SIZE = 30;

/** The Notebox has one instance, so one held-view key. */
const NOTEBOX_HELD_KEY = 'notebox';

function peekHeldNotebox() {
  return peekHeldListView<HeldNoteboxState>('unsorted', NOTEBOX_HELD_KEY, useStore.getState().book?.path ?? null);
}

const CLASSIFICATION_LABELS: Record<ClassificationKind | 'all', string> = {
  all: 'All classifications',
  note: 'Note',
  qa: 'Q&A',
  reference: 'Reference',
  quote: 'Quote',
  code: 'Code',
  todo: 'Todo',
  idea: 'Idea',
  hypothesis: 'Hypothesis',
  factual_claim: 'Factual Claim',
  rule_or_requirement: 'Rule Or Requirement',
  principle: 'Principle',
  preference: 'Preference',
  procedure: 'Procedure',
  context: 'Context',
  analysis_or_interpretation: 'Analysis Or Interpretation',
  narrative: 'Narrative',
};

const ALL_CLASSIFICATIONS: Array<ClassificationKind | 'all'> = [
  'all', 'note', 'qa', 'reference', 'quote', 'code', 'todo', 'idea',
  'hypothesis', 'factual_claim', 'rule_or_requirement', 'principle', 'preference',
  'procedure', 'context', 'analysis_or_interpretation', 'narrative',
];

// Sort key (epoch ms) for a note on the chosen date field; null when the date is absent.
function noteSortKey(note: NoteDto, field: TimelineDateField): number | null {
  const dates = note.metadata.dates;
  const raw = field === 'created'
    ? dates.created
    : field === 'updated'
      ? dates.updated
      : field === 'scheduled'
        ? dates.scheduled?.date
        : field === 'started'
          ? dates.started?.date
          : field === 'due'
            ? dates.due?.date
            : dates.completed?.date;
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
  filterMode: FilterMode;
  includeArchived: boolean;
  includePrivate: boolean;
  sortField: TimelineDateField;
  sortDir: 'desc' | 'asc';
  classificationFilter: ClassificationKind | 'all';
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
  const [error, setError] = useState<string | null>(null);
  const [filterMode, setFilterMode] = useState<FilterMode>(heldAtMount?.state.filterMode ?? 'unsorted');
  const [includeArchived, setIncludeArchived] = useState(heldAtMount?.state.includeArchived ?? false);
  const [includePrivate, setIncludePrivate] = useState(heldAtMount?.state.includePrivate ?? false);
  const [sortField, setSortField] = useState<TimelineDateField>(heldAtMount?.state.sortField ?? 'updated');
  const [sortDir, setSortDir] = useState<'desc' | 'asc'>(heldAtMount?.state.sortDir ?? 'desc');
  const [classificationFilter, setClassificationFilter] = useState<ClassificationKind | 'all'>(
    heldAtMount?.state.classificationFilter ?? 'all',
  );
  const [filterOpen, setFilterOpen] = useState(false);
  const [placementWarnings, setPlacementWarnings] = useState<string[]>([]);
  const filterRef = useRef<HTMLDivElement | null>(null);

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
        if (!isSuperseded()) setError(String(e));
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

  // Close the filter popover on click-outside or Escape (pattern like the Sidebar "New" menu).
  useEffect(() => {
    if (!filterOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (filterRef.current && !filterRef.current.contains(e.target as Node)) setFilterOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => { if (e.key === 'Escape') setFilterOpen(false); };
    document.addEventListener('mousedown', onPointerDown);
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('mousedown', onPointerDown);
      document.removeEventListener('keydown', onKeyDown);
    };
  }, [filterOpen]);

  const activeFilterCount =
    (classificationFilter !== 'all' ? 1 : 0) + (includeArchived ? 1 : 0) + (includePrivate ? 1 : 0);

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

  if (loading) return <div className="uq-state">Loading…</div>;
  if (error) return <div className="uq-state uq-error">{error}</div>;

  return (
    <div className="uq-root">
      <PageHeader title="Notebox">
        <div className="uq-toolbar">
          <div className="uq-filter-toggle" aria-label="Note mode">
            <button
              className={`uq-filter-btn ${filterMode === 'unsorted' ? 'active' : ''}`}
              onClick={() => setFilterMode('unsorted')}
            >
              Unsorted
            </button>
            <button
              className={`uq-filter-btn ${filterMode === 'all' ? 'active' : ''}`}
              onClick={() => setFilterMode('all')}
            >
              All notes
            </button>
            <button
              className={`uq-filter-btn ${filterMode === 'uncategorized' ? 'active' : ''}`}
              onClick={() => setFilterMode('uncategorized')}
            >
              Uncategorized
            </button>
          </div>
          <div className="uq-toolbar-utility">
            <div className="uq-filter" ref={filterRef}>
              <button
                type="button"
                className={`uq-filter-toggle-btn ${activeFilterCount > 0 ? 'active' : ''}`}
                aria-expanded={filterOpen}
                aria-haspopup="true"
                onClick={() => setFilterOpen((v) => !v)}
              >
                <Icon name="filter_list" size={16} />
                <span>Filter{activeFilterCount > 0 ? ` · ${activeFilterCount}` : ''}</span>
              </button>
              {filterOpen && (
                <div className="uq-filter-popover" role="menu">
                  <label className="uq-filter-field">
                    <span className="uq-filter-label">Classification</span>
                    <select
                      className="uq-sort-select uq-classification-select"
                      value={classificationFilter}
                      aria-label="Classification"
                      onChange={(e) => setClassificationFilter(e.target.value as ClassificationKind | 'all')}
                    >
                      {ALL_CLASSIFICATIONS.map((t) => (
                        <option key={t} value={t}>{CLASSIFICATION_LABELS[t]}</option>
                      ))}
                    </select>
                  </label>
                  <label className="uq-filter-check">
                    <input
                      type="checkbox"
                      checked={includeArchived}
                      onChange={(e) => setIncludeArchived(e.target.checked)}
                    />
                    Include archived
                  </label>
                  <label className="uq-filter-check">
                    <input
                      type="checkbox"
                      checked={includePrivate}
                      onChange={(e) => setIncludePrivate(e.target.checked)}
                    />
                    Include private
                  </label>
                </div>
              )}
            </div>
            <label className="uq-sort">
              <span className="uq-sort-label">Sort</span>
              <select
                className="uq-sort-select"
                value={sortField}
                onChange={(e) => setSortField(e.target.value as TimelineDateField)}
              >
                {SORT_FIELDS.map((f) => <option key={f.id} value={f.id}>{f.label}</option>)}
              </select>
              <button
                className="uq-sort-dir"
                type="button"
                title={sortDir === 'desc' ? 'Newest first' : 'Oldest first'}
                aria-label={sortDir === 'desc' ? 'Newest first' : 'Oldest first'}
                onClick={() => setSortDir((d) => (d === 'desc' ? 'asc' : 'desc'))}
              >
                <Icon name={sortDir === 'desc' ? 'arrow_downward' : 'arrow_upward'} size={16} />
              </button>
            </label>
          </div>
        </div>
      </PageHeader>

      {placementWarnings.map((warning) => (
        <p key={warning} className="uq-card-suggestion-note" role="status">{warning}</p>
      ))}
      {sortedNotes.length === 0 ? (
        <div className="uq-empty">
          {filterMode === 'unsorted' && <p>All caught up! Every note has been organised.</p>}
          {filterMode === 'all' && <p>No notes to show.</p>}
          {filterMode === 'uncategorized' && <p>No uncategorized notes. All notes have at least one category.</p>}
        </div>
      ) : (
        <div className="uq-list" ref={attachScrollElement}>
          {shownNotes.map((note) => (
            <div
              key={note.id}
              className="uq-card selectable"
              onClick={() => openEditor(note.id)}
              role="button"
              tabIndex={0}
              onKeyDown={(e) => e.key === 'Enter' && openEditor(note.id)}
            >
              <div className="uq-card-header">
                <span className="uq-card-title">{displayTitle(note.title, note.summary, note.body)}</span>
                {note.metadata.classification.starred && (
                  <Icon name="star" size={14} fill className="uq-card-star" title="Starred" />
                )}
                {includeArchived && note.metadata.lifecycle?.archived && (
                  <span className="uq-card-type uq-card-type--archived">Archived</span>
                )}
                {includePrivate && note.metadata.lifecycle?.hidden && (
                  <span className="uq-card-type uq-card-type--private">Private</span>
                )}
                <HiddenByCategoryBadge note={note} />
                {note.pin_locked && (
                  <span className="uq-card-type uq-card-type--private" title="PIN-locked">
                    <Icon name="lock" size={11} /> Locked
                  </span>
                )}
                <span className="uq-card-type">{CLASSIFICATION_LABELS[note.metadata.classification.kind]}</span>
                {note.type !== 'note' && <span className="uq-card-type">{note.type}</span>}
              </div>
              {note.pin_locked ? (
                <p className="uq-card-summary uq-card-summary--locked">Locked — enter PIN to view</p>
              ) : (
                <>
                  {note.summary && (
                    <p className="uq-card-summary">{note.summary}</p>
                  )}
                  {note.body && (
                    <p className="uq-card-body">{note.body.slice(0, 200)}{note.body.length > 200 ? '…' : ''}</p>
                  )}
                </>
              )}
              {suggestionsByNoteId.has(note.id) && !note.sorted && (
                <PlacementSuggestionLine
                  noteId={note.id}
                  suggestion={suggestionsByNoteId.get(note.id)!}
                  onAccepted={handleSuggestionAccepted}
                />
              )}
              {note.categories.length > 0 && (
                <div className="uq-card-tags">
                  {note.categories.map((c) => (
                    <span key={c} className="uq-tag">#{c}</span>
                  ))}
                </div>
              )}
              <div className="uq-card-date">
                {new Date(note.metadata.dates.created).toLocaleDateString()}
              </div>
            </div>
          ))}
          {/* Intersection sentinel for windowed reveal */}
          {visibleCount < sortedNotes.length && (
            <div ref={sentinelRef} className="uq-sentinel" aria-hidden="true" />
          )}
        </div>
      )}
    </div>
  );
}
