import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { BookInfo, CategoryListing, NoteDto } from '../types';
import { unlockedNote } from '../editor/editorTestFixtures';

const mocks = vi.hoisted(() => ({ bookOrder: vi.fn() }));
vi.mock('./api', () => ({ api: { bookOrder: mocks.bookOrder } }));

import { useStore } from './store';
import {
  bookOrderIsFresh, neighborsInBookOrder, noteStructureMayHaveChanged, recordSavedNoteInBookOrder,
  refreshBookOrder, useBookOrderStore,
} from './bookOrderStore';

const BOOK = '/books/open';
const ORDER = [
  { id: 'a', title: 'A', summary: '' },
  { id: 'b', title: 'B', summary: '' },
  { id: 'c', title: 'C', summary: '' },
];

function freshState() {
  return useBookOrderStore.getState();
}

beforeEach(() => {
  useStore.setState({ book: { path: BOOK } as BookInfo, categories: [] });
  useBookOrderStore.setState({ bookPath: null, order: null, orderStructureRevision: -1, structureRevision: 0 });
  mocks.bookOrder.mockResolvedValue(ORDER);
});

describe('book order cache', () => {
  it('finds neighbours in JS, and none for a note outside the order', () => {
    expect(neighborsInBookOrder(ORDER, 'b')).toEqual({ previous: ORDER[0], next: ORDER[2] });
    expect(neighborsInBookOrder(ORDER, 'a').previous).toBeNull();
    expect(neighborsInBookOrder(ORDER, 'unsorted')).toEqual({ previous: null, next: null });
  });

  it('is fresh after a read and stale after a structure change, keeping the old order', async () => {
    await refreshBookOrder(BOOK);
    expect(bookOrderIsFresh(freshState(), BOOK)).toBe(true);
    expect(bookOrderIsFresh(freshState(), '/books/other')).toBe(false);

    noteStructureMayHaveChanged();
    expect(bookOrderIsFresh(freshState(), BOOK)).toBe(false);
    expect(freshState().order).toEqual(ORDER);
  });

  it('marks a read stale when the structure changed while it ran', async () => {
    let finishRead!: (order: typeof ORDER) => void;
    mocks.bookOrder.mockReturnValue(new Promise((resolve) => { finishRead = resolve; }));
    const read = refreshBookOrder(BOOK);
    noteStructureMayHaveChanged();
    finishRead(ORDER);
    await read;
    expect(bookOrderIsFresh(freshState(), BOOK)).toBe(false);
  });

  it('drops a read that finishes after the book was switched', async () => {
    let finishRead!: (order: typeof ORDER) => void;
    mocks.bookOrder.mockReturnValue(new Promise((resolve) => { finishRead = resolve; }));
    const read = refreshBookOrder(BOOK);
    useStore.setState({ book: { path: '/books/other' } as BookInfo });
    finishRead(ORDER);
    await read;
    expect(freshState().order).toBeNull();
  });

  it('patches a retitle in place but marks a placement or category change stale', async () => {
    await refreshBookOrder(BOOK);
    const before: NoteDto = unlockedNote({ id: 'b', title: 'B', categories: [] });

    recordSavedNoteInBookOrder(before, { ...before, title: 'B renamed' });
    expect(freshState().order?.[1].title).toBe('B renamed');
    expect(bookOrderIsFresh(freshState(), BOOK)).toBe(true);

    recordSavedNoteInBookOrder(before, { ...before, categories: ['garden'] });
    expect(bookOrderIsFresh(freshState(), BOOK)).toBe(false);

    await refreshBookOrder(BOOK);
    recordSavedNoteInBookOrder(before, { ...before, prior: { target: { note: 'a' }, kind: 'new_paragraph' } });
    expect(bookOrderIsFresh(freshState(), BOOK)).toBe(false);
  });

  it('goes stale when a category edit can move chapters or hide notes', async () => {
    await refreshBookOrder(BOOK);
    const garden: CategoryListing = { name: 'garden', long_name: 'garden', heading_level: 2, hidden_in_lists: false };
    useStore.setState({ categories: [garden] });
    expect(bookOrderIsFresh(freshState(), BOOK)).toBe(false);

    await refreshBookOrder(BOOK);
    useStore.setState({ categories: [{ ...garden, icon: 'leaf' }] });
    expect(bookOrderIsFresh(freshState(), BOOK)).toBe(true);
    useStore.setState({ categories: [{ ...garden, hide_tagged_notes: true }] });
    expect(bookOrderIsFresh(freshState(), BOOK)).toBe(false);
  });
});
