import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useStore } from '../../lib/store';
import type { BookInfo } from '../../types';
import { DEFAULT_TASK_PREFERENCES, readTaskPreferences, taskPreferencesStorageKey } from './taskPreferences';
import { INITIAL_TASKS_VIEW_POSITION } from './tasksStoreSlice';

const book: BookInfo = { name: 'A', path: '/books/a', book_id: 'book-1', open_warning: null };
const otherBook: BookInfo = { name: 'B', path: '/books/b', book_id: 'book-2', open_warning: null };
const storageKey = taskPreferencesStorageKey(book) as string;

describe('Tasks preferences and position', () => {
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
    useStore.getState().setBook(null);
  });

  it('defaults to the "Tasks" scope and reads defaults for missing or unparseable values', () => {
    expect(DEFAULT_TASK_PREFERENCES.scope).toBe('tasks');
    expect(readTaskPreferences(null)).toEqual(DEFAULT_TASK_PREFERENCES);
    expect(readTaskPreferences(book)).toEqual(DEFAULT_TASK_PREFERENCES);
    localStorage.setItem(storageKey, '{not json');
    expect(readTaskPreferences(book)).toEqual(DEFAULT_TASK_PREFERENCES);
  });

  it('keeps valid stored fields and replaces invalid ones field by field', () => {
    localStorage.setItem(storageKey, JSON.stringify({
      scope: 'all_notes', layout: 'sideways', selectedCategories: ['garden', 7], selectedPriorities: ['core', 'bogus'],
    }));
    expect(readTaskPreferences(book)).toEqual({
      scope: 'all_notes', layout: 'board', selectedCategories: ['garden'], selectedPriorities: ['core'],
    });
  });

  it('persists per book, never stores an empty importance set, and reads back on reopening', () => {
    useStore.getState().setBook(book);
    useStore.getState().setTaskPreferences({ scope: 'all_notes', layout: 'list', selectedPriorities: [] });
    expect(useStore.getState().taskPreferences.selectedPriorities).toEqual(DEFAULT_TASK_PREFERENCES.selectedPriorities);

    useStore.getState().setBook(otherBook);
    expect(useStore.getState().taskPreferences).toEqual(DEFAULT_TASK_PREFERENCES);
    useStore.getState().setBook(book);
    expect(useStore.getState().taskPreferences.scope).toBe('all_notes');
    expect(useStore.getState().taskPreferences.layout).toBe('list');
  });

  it('forgets the remembered column, scroll and card when another book opens', () => {
    useStore.getState().setBook(book);
    useStore.getState().setTasksViewPosition({ boardColumn: 'active', focusedTaskId: 'n1', scrollTopByPane: { 'board:active': 300 } });
    expect(useStore.getState().tasksViewPosition.boardColumn).toBe('active');
    useStore.getState().setBook(otherBook);
    expect(useStore.getState().tasksViewPosition).toEqual(INITIAL_TASKS_VIEW_POSITION);
  });
});
