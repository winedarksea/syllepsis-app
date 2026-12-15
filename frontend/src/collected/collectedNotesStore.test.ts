import { beforeEach, describe, expect, it } from 'vitest';
import { useStore } from '../lib/store';
import {
  addCollectedEntry, clearCollectedNotes, setCollectedQuestion, swapCollectedEntries, useCollectedNotesStore,
} from './collectedNotesStore';
import { collectedPassage } from './collectedNotesTestFixtures';

const BOOK = { name: 'A', path: '/books/a', book_id: 'a', open_warning: null };
const collectedIds = () => useCollectedNotesStore.getState().entries.map((entry) => entry.noteId);

describe('collected notes store', () => {
  beforeEach(() => {
    useStore.getState().closeBook();
    useStore.getState().setBook(BOOK);
  });

  it('lists a note once, also after a rename or fresh search results, and a passage apart from its note', () => {
    addCollectedEntry({ noteId: 'n-old-title-ULID1', origin: 'search' });
    addCollectedEntry({ noteId: 'n-new-title-ULID1', origin: 'graph' });
    addCollectedEntry({ noteId: 'n-old-title-ULID1', origin: 'search', passage: collectedPassage() });
    addCollectedEntry({ noteId: 'n-old-title-ULID1', origin: 'search', passage: collectedPassage() });
    expect(useCollectedNotesStore.getState().entries.map((entry) => entry.passage?.heading ?? null)).toEqual([null, 'Trial 17']);
  });

  it('survives a change of view and goes when the book closes', () => {
    addCollectedEntry({ noteId: 'a', origin: 'graph' });
    setCollectedQuestion('Why?');
    useStore.getState().openEditor('b');
    useStore.getState().closeEditor();
    expect(collectedIds()).toEqual(['a']);
    useStore.getState().closeBook();
    expect(useCollectedNotesStore.getState()).toMatchObject({ entries: [], question: '' });
  });

  it('swaps two entries over one between them', () => {
    for (const noteId of ['a', 'b', 'c']) addCollectedEntry({ noteId, origin: 'graph' });
    swapCollectedEntries('a', 'c');
    expect(collectedIds()).toEqual(['c', 'b', 'a']);
  });

  it('undoes a clear, keeping what was collected since, but never into another book', () => {
    addCollectedEntry({ noteId: 'a', origin: 'graph' });
    const undo = clearCollectedNotes();
    addCollectedEntry({ noteId: 'b', origin: 'graph' });
    undo();
    expect(collectedIds()).toEqual(['a', 'b']);

    const undoInOldBook = clearCollectedNotes();
    useStore.getState().setBook({ ...BOOK, path: '/books/b' });
    undoInOldBook();
    expect(collectedIds()).toEqual([]);
  });
});
