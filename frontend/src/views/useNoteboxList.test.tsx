// useNoteboxList: the ordered ids are the whole list (not the rendered window), the window grows
// through the sentinel and resets in the same render as a scope change, and a filter change while
// a read is in flight drops the older read.

import { act, cleanup, renderHook, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { dropHeldListView } from '../lib/heldListViewStore';
import { useStore } from '../lib/store';
import type { BookInfo, NoteDto } from '../types';
import { memoryLocalStorage, noteboxNoteFixture } from './noteboxTestFixtures';
import { NOTEBOX_WINDOW_SIZE, useNoteboxList } from './useNoteboxList';

vi.mock('../lib/api', () => ({
  LIST_BODY_PREVIEW_MAX_CHARS: 240,
  api: { listNotePreviews: vi.fn(), sidebarSummary: vi.fn(), importBatches: vi.fn(async () => []) },
}));

const EXTRA_NOTES_BEYOND_WINDOW = 5;
const NOTE_COUNT = NOTEBOX_WINDOW_SIZE + EXTRA_NOTES_BEYOND_WINDOW;

/** Notes updated one day apart, created in the reverse of their display order (updated, newest first). */
function notesUpdatedOneDayApart(count: number): NoteDto[] {
  return Array.from({ length: count }, (_, index) => {
    const note = noteboxNoteFixture({ id: `note-${String(index).padStart(2, '0')}`, title: `Note ${index}` });
    note.metadata.dates.updated = new Date(Date.UTC(2024, 0, 1 + index)).toISOString();
    return note;
  });
}

let intersectionCallbacks: IntersectionObserverCallback[] = [];

class RecordingIntersectionObserver {
  constructor(callback: IntersectionObserverCallback) { intersectionCallbacks.push(callback); }
  observe() {}
  disconnect() {}
}

function revealNextRows() {
  const latest = intersectionCallbacks.at(-1)!;
  act(() => latest([{ isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver));
}

beforeEach(() => {
  dropHeldListView();
  intersectionCallbacks = [];
  vi.stubGlobal('localStorage', memoryLocalStorage());
  vi.stubGlobal('IntersectionObserver', RecordingIntersectionObserver);
  useStore.setState({ view: 'unsorted', book: { path: '/books/open' } as BookInfo });
  vi.mocked(api.listNotePreviews).mockReset();
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('useNoteboxList', () => {
  it('exposes the whole list in display order, not only the rendered window', async () => {
    const notes = notesUpdatedOneDayApart(NOTE_COUNT);
    vi.mocked(api.listNotePreviews).mockImplementation(async (visibility) => (visibility === 'active' ? notes : []));
    const { result } = renderHook(() => useNoteboxList());
    await waitFor(() => expect(result.current.loading).toBe(false));

    const newestFirstIds = [...notes].reverse().map((note) => note.id);
    expect(result.current.orderedNotes.map((note) => note.id)).toEqual(newestFirstIds);
    expect(result.current.shownNotes).toHaveLength(NOTEBOX_WINDOW_SIZE);
    expect(result.current.hasMoreRows).toBe(true);
  });

  it('reveals more rows through the sentinel and resets the window in the same render as a scope change', async () => {
    vi.mocked(api.listNotePreviews).mockImplementation(async (visibility) => (
      visibility === 'active' ? notesUpdatedOneDayApart(NOTE_COUNT) : []
    ));
    const shownCountsByScope: Array<[string, number]> = [];
    const { result } = renderHook(() => {
      const list = useNoteboxList();
      shownCountsByScope.push([list.scope, list.shownNotes.length]);
      return list;
    });
    await waitFor(() => expect(result.current.loading).toBe(false));

    act(() => result.current.attachSentinel(document.createElement('div')));
    revealNextRows();
    expect(result.current.shownNotes).toHaveLength(NOTE_COUNT);
    expect(result.current.hasMoreRows).toBe(false);

    act(() => result.current.setScope('to_place'));
    const shownCountsInAllScope = shownCountsByScope.filter(([scope]) => scope === 'to_place').map(([, count]) => count);
    expect(shownCountsInAllScope.length).toBeGreaterThan(0);
    expect(shownCountsInAllScope.every((count) => count === NOTEBOX_WINDOW_SIZE)).toBe(true);
  });

  it('drops a read that was in flight when Include archived was toggled', async () => {
    const pendingActiveReads: Array<(notes: NoteDto[]) => void> = [];
    vi.mocked(api.listNotePreviews).mockImplementation((visibility) => (
      visibility === 'active'
        ? new Promise<NoteDto[]>((resolve) => { pendingActiveReads.push(resolve); })
        : Promise.resolve([noteboxNoteFixture({ id: 'archived', title: 'Archived', archived: true })])
    ));
    const { result } = renderHook(() => useNoteboxList());
    await waitFor(() => expect(pendingActiveReads).toHaveLength(1));

    act(() => result.current.setFilters({ ...result.current.filters, includeArchived: true }));
    await waitFor(() => expect(pendingActiveReads).toHaveLength(2));
    await act(async () => { pendingActiveReads[1]([noteboxNoteFixture({ id: 'fresh', title: 'Fresh' })]); });
    await act(async () => { pendingActiveReads[0]([noteboxNoteFixture({ id: 'stale', title: 'Stale' })]); });

    expect(result.current.loading).toBe(false);
    expect(result.current.orderedNotes.map((note) => note.id).sort()).toEqual(['archived', 'fresh']);
  });

  it('reports a failed import batch read in This import instead of saying there are no imports', async () => {
    vi.mocked(api.listNotePreviews).mockImplementation(async (visibility) => (
      visibility === 'active' ? notesUpdatedOneDayApart(1) : []
    ));
    vi.mocked(api.importBatches).mockRejectedValueOnce(new Error('worker went away'));
    const { result } = renderHook(() => useNoteboxList());
    act(() => result.current.setScope('this_import'));
    await waitFor(() => expect(result.current.loading).toBe(false));

    expect(result.current.error).not.toBeNull();
    expect(result.current.emptyReason).toBeNull();
  });

  it('reads import progress again after a write only in This import', async () => {
    const [note] = notesUpdatedOneDayApart(1);
    vi.mocked(api.listNotePreviews).mockImplementation(async (visibility) => (visibility === 'active' ? [note] : []));
    vi.mocked(api.importBatches).mockClear();
    const { result } = renderHook(() => useNoteboxList());
    act(() => result.current.setScope('recent'));
    await waitFor(() => expect(result.current.loading).toBe(false));
    await waitFor(() => expect(api.importBatches).toHaveBeenCalled());
    const readsBeforeWrite = vi.mocked(api.importBatches).mock.calls.length;

    act(() => result.current.replaceNote({ ...note, title: 'Renamed' }));
    expect(api.importBatches).toHaveBeenCalledTimes(readsBeforeWrite);

    act(() => result.current.setScope('this_import'));
    await waitFor(() => expect(api.importBatches).toHaveBeenCalledTimes(readsBeforeWrite + 1));
    act(() => result.current.replaceNote({ ...note, title: 'Renamed again' }));
    await waitFor(() => expect(api.importBatches).toHaveBeenCalledTimes(readsBeforeWrite + 2));
  });
});
