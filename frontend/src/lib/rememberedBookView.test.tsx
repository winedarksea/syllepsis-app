import { cleanup, renderHook } from '@testing-library/react';
import { act } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installLocalStorageStub } from '../editor/editorTestFixtures';
import type { BookInfo, CategoryListing } from '../types';
import { NEW_BOOK_STARTING_VIEW, readRememberedBookView, writeRememberedBookView } from './rememberedBookView';
import { useStore } from './store';
import { useRememberLastBookView } from './useRememberLastBookView';

const FIELD_NOTES: BookInfo = { name: 'Field Notes', path: '/books/field-notes', book_id: 'field', open_warning: null };
const GARDEN: BookInfo = { name: 'Garden', path: '/books/garden', book_id: 'garden', open_warning: null };

function categoryListing(name: string, hiddenInLists = false): CategoryListing {
  return { name, long_name: name, heading_level: 1, hidden_in_lists: hiddenInLists } as CategoryListing;
}

function loadSidebarSummary(categories: CategoryListing[]): void {
  act(() => {
    useStore.getState().setCategories(categories);
    useStore.getState().setSidebarSummaryLoaded(true);
  });
}

beforeEach(() => {
  // vitest's jsdom localStorage is unusable; the remembered view reads and writes it.
  installLocalStorageStub();
  useStore.getState().closeBook();
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('readRememberedBookView', () => {
  it('starts a book never opened here on the Notebox', () => {
    expect(readRememberedBookView(FIELD_NOTES)).toEqual({ view: NEW_BOOK_STARTING_VIEW, activeCategory: null });
    expect(NEW_BOOK_STARTING_VIEW).toBe('unsorted');
  });

  it('keeps each book’s last view apart, with the category a category view needs', () => {
    writeRememberedBookView(FIELD_NOTES.path, 'book', null);
    writeRememberedBookView(GARDEN.path, 'category', 'roses');
    expect(readRememberedBookView(FIELD_NOTES)).toEqual({ view: 'book', activeCategory: null });
    expect(readRememberedBookView(GARDEN)).toEqual({ view: 'category', activeCategory: 'roses' });
  });

  it('never remembers the editor, Settings or the hidden-notes view', () => {
    writeRememberedBookView(FIELD_NOTES.path, 'graph', null);
    writeRememberedBookView(FIELD_NOTES.path, 'editor', null);
    writeRememberedBookView(FIELD_NOTES.path, 'settings', null);
    writeRememberedBookView(FIELD_NOTES.path, 'privacy', null);
    expect(readRememberedBookView(FIELD_NOTES).view).toBe('graph');
  });

  it('falls back to the Notebox for unknown, malformed or category-less values', () => {
    const key = 'syllepsis.lastBookView./books/field-notes';
    for (const stored of ['{"view":"constructor"}', '{"view":"category"}', 'not json', '{"view":"editor"}']) {
      localStorage.setItem(key, stored);
      expect(readRememberedBookView(FIELD_NOTES)).toEqual({ view: 'unsorted', activeCategory: null });
    }
  });
});

describe('a book reopens on its last view', () => {
  it('records view changes for the open book and restores them on the next open', () => {
    useStore.getState().setBook(FIELD_NOTES);
    const { unmount } = renderHook(() => useRememberLastBookView());
    act(() => useStore.getState().setView('book'));
    // Opening a note keeps the list it came from as the remembered view.
    act(() => useStore.getState().openEditor('note-1', 'read'));
    unmount();

    useStore.getState().setBook(GARDEN);
    expect(useStore.getState().view).toBe('unsorted');
    useStore.getState().setBook(FIELD_NOTES);
    expect(useStore.getState().view).toBe('book');
  });

  it('files nothing under the old book when another book is opened while it is mounted', () => {
    useStore.getState().setBook(FIELD_NOTES);
    renderHook(() => useRememberLastBookView());
    act(() => useStore.getState().setView('search'));
    act(() => useStore.getState().setBook(GARDEN));
    act(() => useStore.getState().setView('trash'));
    expect(readRememberedBookView(FIELD_NOTES).view).toBe('search');
  });

  it('"Open in that book" lands on the note, and Back returns to that book’s last view', () => {
    writeRememberedBookView(GARDEN.path, 'graph', null);
    // The order openNoteInOtherBook uses.
    useStore.getState().setBook(GARDEN);
    useStore.getState().openEditor('note-in-garden', 'read');
    expect(useStore.getState().view).toBe('editor');
    expect(useStore.getState().editingNoteId).toBe('note-in-garden');

    useStore.getState().closeEditor();
    expect(useStore.getState().view).toBe('graph');
  });

  it('reopens on a remembered category, and on the Notebox once that category turns out to be gone', () => {
    writeRememberedBookView(FIELD_NOTES.path, 'category', 'roses');
    useStore.getState().setBook(FIELD_NOTES);
    expect(useStore.getState()).toMatchObject({ view: 'category', activeCategory: 'roses' });
    renderHook(() => useRememberLastBookView());

    act(() => {
      useStore.getState().setCategories([categoryListing('tulips')]);
      useStore.getState().setSidebarSummaryLoaded(true);
    });
    expect(useStore.getState()).toMatchObject({ view: 'unsorted', activeCategory: null });
    expect(readRememberedBookView(FIELD_NOTES).view).toBe('unsorted');
  });

  it('keeps a remembered category that still exists', () => {
    writeRememberedBookView(FIELD_NOTES.path, 'category', 'roses');
    useStore.getState().setBook(FIELD_NOTES);
    renderHook(() => useRememberLastBookView());

    act(() => {
      useStore.getState().setCategories([categoryListing('roses')]);
      useStore.getState().setSidebarSummaryLoaded(true);
    });
    expect(useStore.getState()).toMatchObject({ view: 'category', activeCategory: 'roses' });
  });

  it('"Open in that book" onto a gone remembered category: Back goes to the Notebox, not the category', () => {
    writeRememberedBookView(GARDEN.path, 'category', 'roses');
    // The order openNoteInOtherBook uses; the categories load only after the note is open.
    useStore.getState().setBook(GARDEN);
    useStore.getState().openEditor('note-in-garden', 'read');
    renderHook(() => useRememberLastBookView());

    loadSidebarSummary([categoryListing('tulips')]);
    expect(useStore.getState()).toMatchObject({ view: 'editor', editingNoteId: 'note-in-garden', activeCategory: null });

    act(() => useStore.getState().closeEditor());
    expect(useStore.getState()).toMatchObject({ view: 'unsorted', activeCategory: null });
  });

  it('"Open in that book" onto a remembered category that still exists keeps Back on that category', () => {
    writeRememberedBookView(GARDEN.path, 'category', 'roses');
    useStore.getState().setBook(GARDEN);
    useStore.getState().openEditor('note-in-garden', 'read');
    renderHook(() => useRememberLastBookView());

    loadSidebarSummary([categoryListing('roses')]);
    act(() => useStore.getState().closeEditor());
    expect(useStore.getState()).toMatchObject({ view: 'category', activeCategory: 'roses' });
  });

  it('never remembers a category hidden from lists; the book reopens on the Notebox', () => {
    useStore.getState().setBook(FIELD_NOTES);
    renderHook(() => useRememberLastBookView());
    loadSidebarSummary([categoryListing('roses'), categoryListing('private', true)]);
    act(() => {
      useStore.getState().setActiveCategory('private');
      useStore.getState().setView('category');
    });
    expect(readRememberedBookView(FIELD_NOTES)).toEqual({ view: 'unsorted', activeCategory: null });

    act(() => useStore.getState().setActiveCategory('roses'));
    expect(readRememberedBookView(FIELD_NOTES)).toEqual({ view: 'category', activeCategory: 'roses' });
  });

  it('leaves a remembered category that was hidden while the book was closed', () => {
    writeRememberedBookView(FIELD_NOTES.path, 'category', 'roses');
    useStore.getState().setBook(FIELD_NOTES);
    renderHook(() => useRememberLastBookView());

    loadSidebarSummary([categoryListing('roses', true)]);
    expect(useStore.getState()).toMatchObject({ view: 'unsorted', activeCategory: null });
  });
});
