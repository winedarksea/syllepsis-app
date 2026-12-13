// The "Other books" search scope: only the filters it honours are offered, this book's filters
// are paused rather than dropped, hits show the text around the match, and "Open in that book"
// switches books through the launcher's open path and then opens the note.

import { act, cleanup, fireEvent, render, renderHook, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { useStore } from '../../lib/store';
import { useToastStore } from '../../lib/toastStore';
import { dropHeldListView } from '../../lib/heldListViewStore';
import type { BookInfo, CrossBookNote } from '../../types';
import { SearchView } from '../SearchView';
import { SUSPENDED_FILTER_CHIP_TITLE } from './SearchFilterChips';
import { useOpenInOtherBook } from './useOpenInOtherBook';
import { createSerializedSaver } from '../../editor/serializedSave';
import { deferred } from '../../editor/editorTestFixtures';

vi.mock('../../lib/api', () => ({
  api: {
    search: vi.fn(async () => ({ hits: [], facets: [] })),
    prepareSearch: vi.fn(async () => undefined),
    getBookConfig: vi.fn(async () => ({ search: { max_passages_per_hit: 2 } })),
    searchAcrossBooks: vi.fn(),
    relatedNotes: vi.fn(async () => []),
    openBook: vi.fn(),
  },
}));

const CURRENT_BOOK: BookInfo = { name: 'Workshop', path: '/books/workshop', book_id: 'book-w', open_warning: null };
const OTHER_BOOK: BookInfo = { name: 'Garden', path: '/books/garden', book_id: 'book-g', open_warning: null };

function crossBookHit(overrides: Partial<CrossBookNote> = {}): CrossBookNote {
  return {
    book_name: OTHER_BOOK.name,
    book_path: OTHER_BOOK.path,
    note_id: 'garden-note',
    title: 'Compost',
    summary: 'How the heap works',
    excerpt: '…turn the **breaker** of the heap weekly…',
    ...overrides,
  };
}

function openFilters() {
  fireEvent.click(screen.getByRole('button', { name: /^Filters/ }));
}

function closeFilters() {
  fireEvent.click(screen.getByRole('button', { name: 'Done' }));
}

async function searchOtherBooksFor(query: string) {
  openFilters();
  fireEvent.click(screen.getByLabelText('Search other books'));
  closeFilters();
  fireEvent.change(screen.getByPlaceholderText('Search your other books…'), { target: { value: query } });
  await screen.findByRole('list', { name: 'Results in other books' });
}

beforeEach(() => {
  dropHeldListView();
  vi.mocked(api.searchAcrossBooks).mockReset();
  vi.mocked(api.openBook).mockReset();
  useToastStore.getState().dismissAllToasts();
  useStore.getState().setBook(CURRENT_BOOK);
  useStore.getState().setView('search');
});

afterEach(() => {
  cleanup();
});

describe('Other books search', () => {
  it('offers only the scope while searching other books, and says why', () => {
    render(<SearchView />);
    openFilters();
    expect(screen.getByLabelText('Updated')).toBeTruthy();

    fireEvent.click(screen.getByLabelText('Search other books'));
    for (const unsupported of ['Visibility', 'Updated', 'Length', 'Starred only']) {
      expect(screen.queryByLabelText(unsupported)).toBeNull();
    }
    expect(screen.queryByRole('group', { name: 'Storage' })).toBeNull();
    expect(screen.getByText(/filters for this book are paused/)).toBeTruthy();
  });

  it('keeps this book\'s filters as paused chips and resumes them on return', async () => {
    vi.mocked(api.searchAcrossBooks).mockResolvedValue([]);
    render(<SearchView />);
    openFilters();
    fireEvent.click(screen.getByLabelText('Starred only'));
    fireEvent.click(screen.getByLabelText('Search other books'));
    closeFilters();

    const paused = screen.getByRole('button', { name: 'Remove paused filter: Starred only' });
    expect(paused.getAttribute('title')).toBe(SUSPENDED_FILTER_CHIP_TITLE);
    expect(screen.getByRole('button', { name: /^Filters \(1\)/ })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Remove filter: Other books' }));
    expect(screen.getByRole('button', { name: 'Remove filter: Starred only' })).toBeTruthy();
  });

  it('shows the text around the match without markdown or link syntax', async () => {
    vi.mocked(api.searchAcrossBooks).mockResolvedValue([crossBookHit()]);
    render(<SearchView />);
    await searchOtherBooksFor('breaker');

    const row = within(screen.getByRole('list', { name: 'Results in other books' })).getByRole('listitem');
    expect(within(row).getByText('Compost')).toBeTruthy();
    expect(within(row).getByText(/turn the breaker of the heap weekly/)).toBeTruthy();
    expect(row.textContent).not.toContain('book:');
    expect(row.textContent).not.toContain('**');
  });

  it('opens the note in its book after switching to that book', async () => {
    vi.mocked(api.searchAcrossBooks).mockResolvedValue([crossBookHit()]);
    vi.mocked(api.openBook).mockResolvedValue(OTHER_BOOK);
    render(<SearchView />);
    await searchOtherBooksFor('breaker');

    fireEvent.click(screen.getByRole('button', { name: 'Open “Compost” in Garden' }));

    await waitFor(() => expect(useStore.getState().book?.path).toBe(OTHER_BOOK.path));
    expect(api.openBook).toHaveBeenCalledExactlyOnceWith(OTHER_BOOK.path);
    expect(useStore.getState().view).toBe('editor');
    expect(useStore.getState().editingNoteId).toBe('garden-note');
    expect(useStore.getState().editingMode).toBe('read');
  });

  it('keeps the current book and says why when the other book cannot be opened', async () => {
    vi.mocked(api.searchAcrossBooks).mockResolvedValue([crossBookHit()]);
    vi.mocked(api.openBook).mockRejectedValue(new Error('folder is gone'));
    render(<SearchView />);
    await searchOtherBooksFor('breaker');

    const open = screen.getByRole('button', { name: 'Open “Compost” in Garden' });
    fireEvent.click(open);

    await waitFor(() => expect(useToastStore.getState().queuedToasts.map((toast) => toast.message))
      .toEqual(['Could not open Garden: folder is gone']));
    expect(useStore.getState().book?.path).toBe(CURRENT_BOOK.path);
    expect(useStore.getState().view).toBe('search');
    await waitFor(() => expect((open as HTMLButtonElement).disabled).toBe(false));
  });

  it('holds this workspace behind a modal while the other book opens', async () => {
    vi.mocked(api.searchAcrossBooks).mockResolvedValue([crossBookHit()]);
    let finishOpening!: (info: BookInfo) => void;
    vi.mocked(api.openBook).mockReturnValue(new Promise<BookInfo>((resolve) => { finishOpening = resolve; }));
    render(<SearchView />);
    await searchOtherBooksFor('breaker');

    fireEvent.click(screen.getByRole('button', { name: 'Open “Compost” in Garden' }));
    expect(await screen.findByRole('dialog', { name: 'Opening Garden…' })).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Open “Compost” in Garden', hidden: true }) as HTMLButtonElement).disabled).toBe(true);

    await act(async () => finishOpening(OTHER_BOOK));
    expect(useStore.getState().editingNoteId).toBe('garden-note');
  });

  it('waits for a pending note save before switching the backend to the other book', async () => {
    vi.mocked(api.searchAcrossBooks).mockResolvedValue([crossBookHit()]);
    vi.mocked(api.openBook).mockResolvedValue(OTHER_BOOK);
    // Stands in for an unmounted editor's flush still writing to this book.
    const unmountFlush = deferred<boolean>();
    const saver = createSerializedSaver({
      persistLatestContent: () => unmountFlush.promise,
      readEditRevision: () => 0,
      markClean: vi.fn(),
      reportUnexpectedError: vi.fn(),
    });
    void saver.save();
    render(<SearchView />);
    await searchOtherBooksFor('breaker');

    fireEvent.click(screen.getByRole('button', { name: 'Open “Compost” in Garden' }));
    expect(await screen.findByRole('dialog', { name: 'Opening Garden…' })).toBeTruthy();
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
    expect(api.openBook).not.toHaveBeenCalled();

    await act(async () => unmountFlush.resolve(true));
    await waitFor(() => expect(api.openBook).toHaveBeenCalledExactlyOnceWith(OTHER_BOOK.path));
    expect(useStore.getState().editingNoteId).toBe('garden-note');
  });

  it('stays in this book when a pending note save fails', async () => {
    vi.mocked(api.searchAcrossBooks).mockResolvedValue([crossBookHit()]);
    const failingFlush = deferred<boolean>();
    const saver = createSerializedSaver({
      persistLatestContent: () => failingFlush.promise,
      readEditRevision: () => 0,
      markClean: vi.fn(),
      reportUnexpectedError: vi.fn(),
    });
    void saver.save();
    render(<SearchView />);
    await searchOtherBooksFor('breaker');

    fireEvent.click(screen.getByRole('button', { name: 'Open “Compost” in Garden' }));
    await act(async () => failingFlush.resolve(false));

    await waitFor(() => expect(useToastStore.getState().queuedToasts.map((toast) => toast.message))
      .toEqual(['A note could not be saved, so Garden was not opened']));
    expect(api.openBook).not.toHaveBeenCalled();
    expect(useStore.getState().book?.path).toBe(CURRENT_BOOK.path);
  });

  it('keeps the first open\'s modal when a second open lands in the same tick', async () => {
    let finishOpening!: (info: BookInfo) => void;
    vi.mocked(api.openBook).mockReturnValue(new Promise<BookInfo>((resolve) => { finishOpening = resolve; }));
    const { result } = renderHook(() => useOpenInOtherBook());

    act(() => {
      result.current.openInBook(crossBookHit());
      result.current.openInBook(crossBookHit({ note_id: 'second-note' }));
    });
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });

    expect(result.current.openingHit?.note_id).toBe('garden-note');
    expect(api.openBook).toHaveBeenCalledTimes(1);
    await act(async () => finishOpening(OTHER_BOOK));
    expect(useStore.getState().editingNoteId).toBe('garden-note');
  });
});
