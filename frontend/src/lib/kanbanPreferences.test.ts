import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { DEFAULT_KANBAN_PREFS, kanbanPrefsKey, readKanbanPrefs } from './kanbanPreferences';
import { useStore } from './store';
import type { BookInfo } from '../types';

const book: BookInfo = { name: 'A', path: '/books/a', book_id: 'book-1', open_warning: null };
const storageKey = kanbanPrefsKey(book) as string;

describe('Kanban preferences', () => {
  // The test runner's localStorage is not usable, so the store sees an in-memory Storage.
  beforeEach(() => {
    const values = new Map<string, string>();
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => values.get(key) ?? null,
      setItem: (key: string, value: string) => { values.set(key, value); },
      removeItem: (key: string) => { values.delete(key); },
      clear: () => values.clear(),
    });
  });
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('reads defaults without a book, without a stored value and for unparseable JSON', () => {
    expect(readKanbanPrefs(null)).toEqual(DEFAULT_KANBAN_PREFS);
    expect(readKanbanPrefs(book)).toEqual(DEFAULT_KANBAN_PREFS);
    localStorage.setItem(storageKey, '{not json');
    expect(readKanbanPrefs(book)).toEqual(DEFAULT_KANBAN_PREFS);
  });

  it('keeps valid stored fields and replaces invalid ones field by field', () => {
    localStorage.setItem(storageKey, JSON.stringify({
      selectedCategories: ['garden'],
      selectedPriorities: ['core', 'bogus'],
      showNoStatus: 'yes',
      colorBy: 'importance',
    }));
    expect(readKanbanPrefs(book)).toEqual({
      selectedCategories: ['garden'],
      selectedPriorities: ['core'],
      showNoStatus: true,
      colorBy: 'importance',
    });
  });

  it('store setters persist the whole set per book and opening the book reads it back', () => {
    useStore.getState().setBook(book);
    useStore.getState().setKanbanSelectedCategories(['garden']);
    useStore.getState().setKanbanShowNoStatus(false);
    useStore.getState().setKanbanColorBy('category');
    useStore.getState().setKanbanSelectedPriorities([]);

    expect(useStore.getState().kanbanSelectedPriorities).toEqual(DEFAULT_KANBAN_PREFS.selectedPriorities);
    expect(JSON.parse(localStorage.getItem(storageKey) as string)).toEqual({
      selectedCategories: ['garden'],
      selectedPriorities: DEFAULT_KANBAN_PREFS.selectedPriorities,
      showNoStatus: false,
      colorBy: 'category',
    });

    useStore.getState().setBook(null);
    expect(useStore.getState().kanbanColorBy).toBe('classification');
    useStore.getState().setBook(book);
    const state = useStore.getState();
    expect(state.kanbanSelectedCategories).toEqual(['garden']);
    expect(state.kanbanShowNoStatus).toBe(false);
    expect(state.kanbanColorBy).toBe('category');
  });
});
