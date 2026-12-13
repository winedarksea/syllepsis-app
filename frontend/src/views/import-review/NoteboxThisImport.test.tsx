// Notebox ▸ This import: one import's notes still to review, grouped, under "n of m reviewed";
// "Resume review" enters it from another scope and "Resume later" leaves it.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { dropHeldListView } from '../../lib/heldListViewStore';
import { placementApi } from '../../lib/placementApi';
import { useStore } from '../../lib/store';
import type { BookConfig, BookInfo, NoteDto } from '../../types';
import { memoryLocalStorage, noteboxNoteFixture } from '../noteboxTestFixtures';
import { readNoteboxScopePreference, writeNoteboxScopePreference } from '../noteboxScopePreference';
import { UnsortedQueue } from '../UnsortedQueue';
import { importBatchSummary, importedNote } from './importReviewTestFixtures';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../../lib/api', () => ({
  LIST_BODY_PREVIEW_MAX_CHARS: 240,
  api: {
    listNotePreviews: vi.fn(),
    importBatches: vi.fn(),
    sidebarSummary: vi.fn(async () => ({ categories: [], unsorted_note_count: 0, category_note_counts: {} })),
    getBookConfig: vi.fn(),
  },
}));
vi.mock('../../lib/placementApi', () => ({
  placementApi: { placementSuggestions: vi.fn(), bulkAddNoteCategory: vi.fn(), placeNote: vi.fn() },
}));

const BATCH_ID = '01jf3k6w0000000000000000aa';
const BOOK = { path: '/books/open' } as BookInfo;

const activeNotes: NoteDto[] = [
  importedNote(BATCH_ID, { id: 'trial-1', title: 'Trial 1', categories: ['trials'] }),
  importedNote(BATCH_ID, { id: 'trial-1-again', title: 'Trial 1 again', categories: ['trials'] }),
  importedNote(BATCH_ID, { id: 'loose', title: 'Loose thought' }),
  importedNote(BATCH_ID, { id: 'placed', title: 'Already placed', categories: ['trials'], sorted: true }),
  noteboxNoteFixture({ id: 'own', title: 'My own note' }),
];

const batch = importBatchSummary({
  id: BATCH_ID, label: 'trials.md', total_count: 5, reviewed_count: 2,
  uncategorized_count: 1, possible_repeat_note_ids: ['trial-1-again'],
});

beforeEach(() => {
  dropHeldListView();
  vi.stubGlobal('localStorage', memoryLocalStorage());
  vi.mocked(api.listNotePreviews).mockImplementation(async (visibility) => (visibility === 'active' ? activeNotes : []));
  vi.mocked(api.importBatches).mockResolvedValue([batch]);
  vi.mocked(api.getBookConfig).mockResolvedValue({ placement: { suggestion_batch_note_limit: 100 } } as BookConfig);
  vi.mocked(placementApi.placementSuggestions).mockResolvedValue([]);
  useStore.setState({ view: 'unsorted', book: BOOK, editingNoteId: null, categories: [] });
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

const rowTitles = () => [...document.querySelectorAll('.list-row__title')].map((title) => title.textContent);
const groupHeadingTexts = () => [...document.querySelectorAll('.import-review-group-heading')].map((heading) => heading.textContent);

describe('Notebox This import', () => {
  it('lists the import\'s notes still to review in groups under its progress', async () => {
    writeNoteboxScopePreference(BOOK, 'this_import');
    render(<UnsortedQueue />);

    const progress = await screen.findByRole('status', { name: 'Import review progress' });
    expect(within(progress).getByText(/trials\.md/)).toBeTruthy();
    expect(within(progress).getByText('2 of 5 reviewed · 1 uncategorized · 1 possible repeat')).toBeTruthy();
    // Placed and hand-written notes are not part of what is left to review.
    expect(rowTitles()).toEqual(['Trial 1 again', 'Trial 1', 'Loose thought']);
    expect(groupHeadingTexts()).toEqual(['Possible repeats1', 'trials1', 'Uncategorized1']);
  });

  it('is entered from another scope with "Resume review" and left with "Resume later"', async () => {
    render(<UnsortedQueue />);
    fireEvent.click(await screen.findByRole('button', { name: 'Resume review' }));

    await screen.findByRole('status', { name: 'Import review progress' });
    expect(readNoteboxScopePreference(BOOK)).toBe('this_import');
    expect(rowTitles()).toEqual(['Trial 1 again', 'Trial 1', 'Loose thought']);

    fireEvent.click(screen.getByRole('button', { name: 'Resume later' }));
    await waitFor(() => expect(rowTitles()).toHaveLength(activeNotes.length));
    expect(readNoteboxScopePreference(BOOK)).toBe('recent');
  });

  it('says so when the book has no imports, instead of an empty list', async () => {
    vi.mocked(api.importBatches).mockResolvedValue([]);
    writeNoteboxScopePreference(BOOK, 'this_import');
    render(<UnsortedQueue />);
    expect(await screen.findByText('No imports to review')).toBeTruthy();
  });
});
