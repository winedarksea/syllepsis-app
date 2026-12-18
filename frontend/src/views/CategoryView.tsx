// Shows all notes assigned to a single category. Reads all visible notes filtered client-side.
// Notes a category hides (hide_tagged_notes) are never listed here; only their count is shown so
// the page doesn't look empty. The Notebox lists them with Include private on.
// "New in …" creates a note in this category; useCapturedNotesOnReturn shows where it went on Back.
// The search button opens Search filtered to this category, to find one note among many.
// Category upkeep (pin, edit, delete) waits in the More menu and CategoryEditorPanel.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, LIST_BODY_PREVIEW_MAX_CHARS } from '../lib/api';
import { currentBookChangeMarks, runDeferredRevalidation } from '../lib/bookChangeMarks';
import { patchSavedNotesIntoList, peekHeldListView } from '../lib/heldListViewStore';
import { useHeldListView } from '../lib/useHeldListView';
import { requestConfirmation } from '../lib/confirmDialogStore';
import { useStore } from '../lib/store';
import { compareNotesBy } from '../lib/listSortOrder';
import { useListSortPreference } from '../lib/listSortPreferenceStore';
import { categoryHidesItsNotes, categoryKeepsItsNotesOutOfSearch } from '../lib/categoryVisibility';
import { createNewNoteInCategory } from '../lib/newNoteActions';
import { useMediaQuery } from '../lib/useMediaQuery';
import { EmptyState } from '../components/EmptyState';
import { ListSortMenu } from '../components/ListSortMenu';
import { PAGE_HEADER_OVERFLOW_QUERY, PageHeader } from '../components/PageHeader';
import { Icon } from '../components/Icon';
import { OverflowMenu, type OverflowMenuEntry } from '../components/OverflowMenu';
import { CategoryEditorPanel } from './CategoryEditorPanel';
import { CategoryNoteRow } from './CategoryNoteRow';
import { useCapturedNotesOnReturn } from './useCapturedNotesOnReturn';
import { useCategoryPinAction } from './useCategoryPinAction';
import type { NoteDto } from '../types';
import './CategoryView.css';

const HEADER_BUTTON_ICON_SIZE = 16;

/** What a category page keeps while the editor is open (keyed by category name). */
interface HeldCategoryViewState {
  notes: NoteDto[];
  hiddenNoteCount: number;
}

function peekHeldCategoryView(category: string | null) {
  if (!category) return null;
  return peekHeldListView<HeldCategoryViewState>('category', category, useStore.getState().book?.path ?? null);
}

export function CategoryView() {
  const {
    activeCategory, openEditor, categories, setCategories, setActiveCategory, setView, openSearchFilteredToCategories,
  } = useStore();
  // Read once on mount; `useHeldListView` below holds the latest state again on unmount.
  const [heldAtMount] = useState(() => peekHeldCategoryView(activeCategory));
  const [loadedNotes, setNotes] = useState<NoteDto[]>(() => (
    heldAtMount
      ? patchSavedNotesIntoList(heldAtMount.state.notes, heldAtMount.savedNotes, LIST_BODY_PREVIEW_MAX_CHARS)
        // The category may have been removed in the editor just now.
        .filter((note) => activeCategory !== null && note.categories.includes(activeCategory))
      : []
  ));
  const [hiddenNoteCount, setHiddenNoteCount] = useState(heldAtMount?.state.hiddenNoteCount ?? 0);
  const [loadedForCategory, setLoadedForCategory] = useState<string | null>(heldAtMount ? activeCategory : null);
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [categoryAtMount] = useState(activeCategory);

  const addToList = useCallback((added: NoteDto) => setNotes((shown) => (
    [...shown.filter((note) => note.id !== added.id), added]
  )), []);
  const removeFromList = useCallback((noteId: string) => setNotes((shown) => shown.filter((note) => note.id !== noteId)), []);
  const { justCapturedNoteId, noteIdsBeingDiscarded, rowsRef } = useCapturedNotesOnReturn({
    category: activeCategory,
    returnedFromEditor: heldAtMount !== null && activeCategory === categoryAtMount,
    listedNotes: loadedNotes,
    addToList,
    removeFromList,
  });
  const notes = useMemo(
    () => loadedNotes.filter((note) => !noteIdsBeingDiscarded.has(note.id)), [loadedNotes, noteIdsBeingDiscarded],
  );

  const [sortOrder, setSortOrder] = useListSortPreference('category');
  // Sorted at render so a new sort order applies without a reload; the held snapshot stays unsorted.
  const sortedNotes = useMemo(() => [...notes].sort(compareNotesBy(sortOrder)), [notes, sortOrder]);

  const cat = categories.find((c) => c.name === activeCategory) ?? null;
  const categoryPinAction = useCategoryPinAction(activeCategory);

  const loading = !!activeCategory && loadedForCategory !== activeCategory;
  const { attachScrollElement, recordShownStateFreshAsOf } = useHeldListView<HeldCategoryViewState>({
    view: 'category',
    key: activeCategory ?? '',
    snapshot: { notes, hiddenNoteCount },
    ready: !!activeCategory && !loading && error === null,
  });

  const refresh = useCallback(() => {
    if (!activeCategory) return;
    const marksAtStart = currentBookChangeMarks();
    // Cards show only a short slice of each body, so bodies arrive as previews.
    Promise.all([api.listNotePreviews(), api.categoryHiddenNoteCount(activeCategory)])
      .then(([visible, hiddenCount]) => {
        recordShownStateFreshAsOf(marksAtStart);
        setHiddenNoteCount(hiddenCount);
        setNotes(visible.filter((n) => n.categories.includes(activeCategory)));
        setError(null);
        setLoadedForCategory(activeCategory);
      })
      .catch((e) => {
        setError(String(e));
        setLoadedForCategory(activeCategory);
      });
  }, [activeCategory, recordShownStateFreshAsOf]);

  // Back from the editor shows the held page at once: no refetch when nothing changed, else the
  // saved notes are patched in and the page revalidated once idle (cancelled if a note is opened
  // first). Another category, chosen while mounted, loads as usual.
  const refreshAtMountRef = useRef(refresh);
  useEffect(() => {
    if (heldAtMount && refresh === refreshAtMountRef.current) {
      return heldAtMount.changed ? runDeferredRevalidation(refresh) : undefined;
    }
    refresh();
  }, [heldAtMount, refresh]);
  useEffect(() => { setEditing(false); }, [activeCategory]);

  const phoneHeader = useMediaQuery(PAGE_HEADER_OVERFLOW_QUERY);

  const handleSave = useCallback(async () => {
    const cats = await api.allCategories();
    setCategories(cats);
    setEditing(false);
  }, [setCategories]);

  // A privacy toggle changes which notes are hidden: reload categories and the note list, but
  // keep the editor open.
  const handlePrivacyChanged = useCallback(async () => {
    setCategories(await api.allCategories());
    refresh();
  }, [refresh, setCategories]);

  const handleDelete = useCallback(async () => {
    if (!activeCategory || notes.length > 0 || hiddenNoteCount > 0 || deleting) return;
    const confirmed = await requestConfirmation({
      message: `Delete the empty category #${activeCategory}? This cannot be undone.`,
      confirmLabel: 'Delete category',
      destructive: true,
    });
    if (!confirmed) return;
    setDeleting(true);
    setError(null);
    try {
      await api.deleteCategory(activeCategory);
      const cats = await api.allCategories();
      setCategories(cats);
      setActiveCategory(null);
      setView('unsorted');
    } catch (e) {
      setError(String(e));
    } finally {
      setDeleting(false);
    }
  }, [activeCategory, deleting, hiddenNoteCount, notes.length, setActiveCategory, setCategories, setView]);

  if (!activeCategory) {
    return <div className="cv-state">Select a category from the sidebar.</div>;
  }

  if (loading) return <div className="cv-state">Loading…</div>;
  if (error) return <div className="cv-state cv-error">{error}</div>;

  const categoryHasNotes = notes.length > 0 || hiddenNoteCount > 0;
  const categoryMenuItems: OverflowMenuEntry[] = [
    ...(categoryPinAction ? [categoryPinAction] : []),
    {
      key: 'edit',
      label: editing ? 'Close category editor' : 'Edit category',
      icon: editing ? 'close' : 'edit',
      onSelect: () => setEditing((open) => !open),
      ariaExpanded: editing,
    },
    {
      key: 'delete',
      label: 'Delete category',
      icon: 'delete',
      danger: true,
      onSelect: handleDelete,
      disabled: !cat || categoryHasNotes || deleting,
      title: categoryHasNotes ? 'Only empty categories can be deleted' : 'Delete empty category',
    },
  ];

  const categoryLabel = cat?.long_name || activeCategory;
  const newNoteLabel = `New in ${categoryLabel}`;
  const searchLabel = `Search in ${categoryLabel}`;
  const createNoteHere = () => createNewNoteInCategory(activeCategory);
  const hidesItsNotes = categoryHidesItsNotes(activeCategory, categories);
  const noteCount = <span className="cv-count">{notes.length} note{notes.length !== 1 ? 's' : ''}</span>;
  const showsEmptyState = !editing && notes.length === 0 && hiddenNoteCount === 0;
  // The empty state carries the same action as its one primary button.
  const newNoteButton = editing ? null : (
    <button
      type="button"
      className={`btn cv-new-note${showsEmptyState ? '' : ' btn--primary'}`}
      title={newNoteLabel}
      onClick={createNoteHere}
    >
      <Icon name="add" size={HEADER_BUTTON_ICON_SIZE} />
      <span className="cv-new-note__label">{newNoteLabel}</span>
    </button>
  );

  // Only this category's name, not its subcategories': the page lists notes tagged with exactly
  // this name and Search's category filter matches exact names. Search still skips listed notes
  // that are locked or kept out of search one by one. No button when nothing could match: nothing
  // listed (notes the category hides are not searchable either), or the category or one above it
  // keeps its notes out of search. The glyph is not the plain magnifier, which narrow shells
  // already show in the title row for all of Search.
  const searchCanMatch = notes.length > 0 && !categoryKeepsItsNotesOutOfSearch(activeCategory, categories);
  const searchButton = editing || !searchCanMatch ? null : (
    <button
      type="button"
      className="btn btn--ghost btn--icon cv-search-in-category"
      aria-label={searchLabel}
      title={searchLabel}
      onClick={() => openSearchFilteredToCategories([activeCategory])}
    >
      <Icon name="manage_search" size={HEADER_BUTTON_ICON_SIZE} />
    </button>
  );

  return (
    <div className="cv-root">
      <PageHeader
        alignToListColumn
        toolsBesideTitle
        icon={cat?.icon ? <span className="cv-icon">{cat.icon}</span> : undefined}
        title={
          <>
            {cat?.long_name || activeCategory}
            {!phoneHeader && noteCount}
          </>
        }
        secondary={
          <>
            <span className="cv-hashtag">#{activeCategory}</span>
            {/* A phone's title row has room for the title only: the count and New join the hashtag. */}
            {phoneHeader && noteCount}
            {phoneHeader && searchButton}
            {phoneHeader && newNoteButton}
          </>
        }
      >
        {!editing && notes.length > 1 && (
          <ListSortMenu
            order={sortOrder}
            onChange={setSortOrder}
            ariaLabel="Sort category notes"
          />
        )}
        {!phoneHeader && searchButton}
        {!phoneHeader && newNoteButton}
        <OverflowMenu
          items={categoryMenuItems}
          triggerAriaLabel="More actions"
          triggerTitle="More actions"
          triggerClassName="btn btn--ghost btn--icon page-header-overflow-trigger"
          menuAriaLabel="Category actions"
        />
      </PageHeader>

      {editing && cat && (
        <CategoryEditorPanel
          cat={cat}
          onSave={handleSave}
          onCancel={() => setEditing(false)}
          onPrivacyChanged={handlePrivacyChanged}
        />
      )}

      {!editing && (hidesItsNotes || hiddenNoteCount > 0) && (
        <div className="cv-hidden-count list-row-column" role="note">
          {hidesItsNotes && 'This category hides its notes, so a new note here is saved but not listed. '}
          {hiddenNoteCount > 0 && `${hiddenNoteCount} note${hiddenNoteCount !== 1 ? 's' : ''} hidden by this category. `}
          To see hidden notes, open the Notebox and turn on Include private in Filters.
        </div>
      )}

      {showsEmptyState ? (
        <EmptyState
          title="No notes in this category yet"
          action={{ label: newNoteLabel, icon: 'add', onClick: createNoteHere }}
        />
      ) : !editing && notes.length > 0 ? (
        <div className="cv-list selectable" ref={attachScrollElement}>
          <div className="list-row-column">
            <ul className="cv-rows" ref={rowsRef}>
              {sortedNotes.map((note) => (
                <CategoryNoteRow
                  key={note.id} note={note} onOpen={openEditor} sortOrder={sortOrder}
                  justCaptured={note.id === justCapturedNoteId}
                />
              ))}
            </ul>
          </div>
        </div>
      ) : null}
    </div>
  );
}
