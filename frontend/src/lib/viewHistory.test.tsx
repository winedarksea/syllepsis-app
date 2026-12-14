import { act, cleanup, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { useStore } from './store';
import { useHeldListViewStore, type HeldListView } from './heldListViewStore';
import { dispatchBackPress, hasBackLayers, resetBackLayersForTests } from './backLayers';
import {
  entriesAfterLeaving, goBackView, keepHeldListViewForHistory, locationLeft, useViewHistoryStore,
  VIEW_HISTORY_HELD_LIST_MAX_ENTRIES, VIEW_HISTORY_MAX_ENTRIES, type ViewHistoryEntry,
} from './viewHistory';
import { useWorkspaceBackLayers } from './useWorkspaceBackLayers';
import { EMPTY_READING_TRAIL } from './readingTrail';
import type { BookInfo, CategoryListing } from '../types';

const BOOK = { path: '/books/house', name: 'House' } as BookInfo;
const categoryListing = (name: string) => ({ name, hidden_in_lists: false }) as CategoryListing;

function heldList(view: HeldListView<unknown>['view'], key: string, state: unknown): HeldListView<unknown> {
  return { view, key, bookPath: BOOK.path, state, scrollTop: 240, marks: {} as HeldListView<unknown>['marks'], savedNotes: [] };
}

const at = (view: ViewHistoryEntry['view'], activeCategory: string | null = null) => ({
  view, activeCategory, readingTrail: EMPTY_READING_TRAIL,
});

describe('locationLeft', () => {
  it('records view and category moves but not opening a note or Back out of it', () => {
    expect(locationLeft(at('search'), at('tasks'))).toEqual({ view: 'search', activeCategory: null });
    expect(locationLeft(at('category', 'garden'), at('category', 'budget'))).toEqual({ view: 'category', activeCategory: 'garden' });
    expect(locationLeft(at('search'), at('editor'))).toBeNull();
    const editorFromSearch = { view: 'editor' as const, activeCategory: null, readingTrail: { entries: [{ kind: 'view' as const, view: 'search' as const }], scrollToRestore: null } };
    expect(locationLeft(editorFromSearch, at('search'))).toBeNull();
    // Leaving a note for another view: Back returns to the list the note was opened from.
    expect(locationLeft(editorFromSearch, at('tasks'))).toEqual({ view: 'search', activeCategory: null });
    expect(locationLeft(at('category', null), at('unsorted'))).toBeNull();
  });
});

describe('entriesAfterLeaving', () => {
  it('caps the history and keeps held lists only on the newest entries', () => {
    let entries: ViewHistoryEntry[] = [];
    for (let index = 0; index < VIEW_HISTORY_MAX_ENTRIES + 5; index++) {
      entries = entriesAfterLeaving(entries, { view: 'category', activeCategory: `c${index}` });
      entries = [...entries.slice(0, -1), { ...entries.at(-1)!, heldListView: heldList('category', `c${index}`, index) }];
    }
    expect(entries).toHaveLength(VIEW_HISTORY_MAX_ENTRIES);
    expect(entries[0].activeCategory).toBe('c5');
    entries = entriesAfterLeaving(entries, { view: 'search', activeCategory: null });
    expect(entries.filter((entry) => entry.heldListView)).toHaveLength(VIEW_HISTORY_HELD_LIST_MAX_ENTRIES - 1);
  });
});

describe('view history in a workspace', () => {
  beforeEach(() => {
    useStore.getState().setBook(BOOK);
    useStore.setState({ view: 'unsorted', categories: [categoryListing('garden'), categoryListing('budget')] });
    useHeldListViewStore.setState({ held: null });
  });

  afterEach(() => {
    cleanup();
    resetBackLayersForTests();
    useStore.getState().setBook(null);
  });

  it('Back from Tasks returns to Search with its held query, then to the Notebox, then leaves', () => {
    renderHook(() => useWorkspaceBackLayers());
    expect(hasBackLayers()).toBe(false);
    act(() => useStore.getState().setView('search'));
    act(() => useStore.getState().setView('tasks'));
    // The workspace hands the Search session it held on unmount to the history.
    const searchSession = heldList('search', 'search', { query: 'insulation' });
    keepHeldListViewForHistory(searchSession);
    useHeldListViewStore.setState({ held: null });

    act(() => { dispatchBackPress(); });
    expect(useStore.getState().view).toBe('search');
    expect(useHeldListViewStore.getState().held).toBe(searchSession);
    act(() => { dispatchBackPress(); });
    expect(useStore.getState().view).toBe('unsorted');
    // Restoring is not itself recorded, so the root is reached and Back is released.
    expect(useViewHistoryStore.getState().entries).toHaveLength(0);
    expect(hasBackLayers()).toBe(false);
  });

  it('closes the drawer before popping a view', () => {
    renderHook(() => useWorkspaceBackLayers());
    act(() => useStore.getState().setView('graph'));
    act(() => useStore.getState().setSidebarOpen(true));
    act(() => { dispatchBackPress(); });
    expect(useStore.getState().sidebarOpen).toBe(false);
    expect(useStore.getState().view).toBe('graph');
    act(() => { dispatchBackPress(); });
    expect(useStore.getState().view).toBe('unsorted');
  });

  it('returns to the category that was left, skipping one deleted since', () => {
    renderHook(() => useWorkspaceBackLayers());
    act(() => { useStore.getState().setActiveCategory('garden'); useStore.getState().setView('category'); });
    act(() => { useStore.getState().setActiveCategory('budget'); useStore.getState().setView('category'); });
    act(() => useStore.getState().setView('stats'));
    act(() => { goBackView(); });
    expect(useStore.getState()).toMatchObject({ view: 'category', activeCategory: 'budget' });
    act(() => useStore.setState({ categories: [categoryListing('budget')] }));
    act(() => useStore.getState().setView('stats'));
    act(() => { goBackView(); });
    act(() => { goBackView(); });
    // "garden" was deleted: Back skips it to the Notebox the writer started on.
    expect(useStore.getState()).toMatchObject({ view: 'unsorted' });
  });

  it('releases Back at the root when only deleted categories remain in the history', () => {
    // The book opened on the "garden" category, so it is the only entry once the writer leaves.
    useStore.setState({ view: 'category', activeCategory: 'garden' });
    renderHook(() => useWorkspaceBackLayers());
    act(() => useStore.getState().setView('unsorted'));
    expect(hasBackLayers()).toBe(true);
    // "garden" is deleted while the writer sits at the Notebox: the first Back must leave the app.
    act(() => useStore.setState({ categories: [categoryListing('budget')] }));
    expect(useViewHistoryStore.getState().entries).toHaveLength(1);
    expect(hasBackLayers()).toBe(false);
    expect(dispatchBackPress()).toBe(false);
  });

  it('starts empty for each open book', () => {
    const { unmount } = renderHook(() => useWorkspaceBackLayers());
    act(() => useStore.getState().setView('search'));
    expect(useViewHistoryStore.getState().entries).toHaveLength(1);
    unmount();
    expect(useViewHistoryStore.getState().entries).toHaveLength(0);
  });
});
