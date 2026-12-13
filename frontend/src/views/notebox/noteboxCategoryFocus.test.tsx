// "n unplaced notes tagged #x" from Book View ▸ Arrange: the Notebox opens on To place (over a
// remembered scope), lists only notes tagged #x, and its chip clears the focus.
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { placementApi } from '../../lib/placementApi';
import { useStore } from '../../lib/store';
import type { BookConfig, BookInfo } from '../../types';
import { UnsortedQueue } from '../UnsortedQueue';
import { writeNoteboxScopePreference } from '../noteboxScopePreference';
import { memoryLocalStorage, noteboxNoteFixture as noteDto } from '../noteboxTestFixtures';
import { clearNoteboxCategoryFocus, openNoteboxToPlaceForCategory, useNoteboxCategoryFocusStore } from './noteboxCategoryFocus';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../../lib/api', () => ({
  LIST_BODY_PREVIEW_MAX_CHARS: 240,
  api: {
    listNotePreviews: vi.fn(), sidebarSummary: vi.fn(), getBookConfig: vi.fn(), createNote: vi.fn(), importBatches: vi.fn(async () => []),
  },
}));
vi.mock('../../lib/placementApi', () => ({ placementApi: { placementSuggestions: vi.fn(), addNoteCategory: vi.fn() } }));

const BOOK = { name: 'Book', path: '/books/one', book_id: 'book-one', open_warning: null, sync_notice: null } as BookInfo;
const shownTitles = () => Array.from(document.querySelectorAll('.list-row__title'), (title) => title.textContent);

beforeEach(() => {
  vi.stubGlobal('localStorage', memoryLocalStorage());
  vi.mocked(api.getBookConfig).mockResolvedValue({ placement: { suggestion_batch_note_limit: 100 } } as BookConfig);
  vi.mocked(placementApi.placementSuggestions).mockResolvedValue([]);
  vi.mocked(api.listNotePreviews).mockImplementation(async (visibility) => (visibility === 'active' ? [
    noteDto({ id: 'a', title: 'Window quotes', categories: ['windows'] }),
    noteDto({ id: 'b', title: 'Placed window note', categories: ['windows'], sorted: true }),
    noteDto({ id: 'c', title: 'Driveway', categories: ['budget'] }),
  ] : []));
  useStore.setState({ view: 'book', unsortedCount: 0, editingNoteId: null, book: BOOK });
  clearNoteboxCategoryFocus();
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('Notebox category focus', () => {
  it('opens on To place over the remembered scope and lists only notes tagged with the category', async () => {
    writeNoteboxScopePreference(BOOK, 'recent');
    openNoteboxToPlaceForCategory('windows');
    expect(useStore.getState().view).toBe('unsorted');
    render(<UnsortedQueue />);
    expect(await screen.findByText('Window quotes')).toBeTruthy();
    expect(shownTitles()).toEqual(['Window quotes']);
    expect(screen.getByRole('button', { name: /^Showing: To place/ })).toBeTruthy();
    expect(useNoteboxCategoryFocusStore.getState().requestedScope).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Show all notes, not only #windows' }));
    expect(shownTitles()).toEqual(expect.arrayContaining(['Window quotes', 'Driveway']));
    expect(screen.queryByText(/Only notes tagged/)).toBeNull();
  });

  it('ignores a focus set in another book', async () => {
    openNoteboxToPlaceForCategory('windows');
    useStore.setState({ book: { ...BOOK, path: '/books/two' } });
    render(<UnsortedQueue />);
    expect(await screen.findByText('Driveway')).toBeTruthy();
    expect(screen.queryByText(/Only notes tagged/)).toBeNull();
  });
});
