// Notebox ▸ This import: one import's notes still to review, grouped, under "n of m sorted";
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
import { importBatchSummary, importedNote, possibleRepeat } from './importReviewTestFixtures';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../../lib/api', () => ({
  LIST_BODY_PREVIEW_MAX_CHARS: 240,
  api: {
    listNotePreviews: vi.fn(),
    importBatches: vi.fn(),
    listOpenQuestions: vi.fn(async () => []),
    getNote: vi.fn(),
    overlapCandidates: vi.fn(async () => []),
    compareNoteWording: vi.fn(async () => null),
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
  uncategorized_count: 1, possible_repeats: [possibleRepeat('trial-1-again', {
    relation: 'different_values',
    difference: {
      own_text: '10°', other_text: '20°', is_value: true,
      own_range: { byte_start: 0, byte_end: 4 }, other_range: { byte_start: 0, byte_end: 4 },
    },
  })],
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
    expect(within(progress).getByText('2 of 5 sorted · 1 uncategorized · 1 possible repeat')).toBeTruthy();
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

  it('compares two selected notes and comes back to the same selection', async () => {
    vi.mocked(api.getNote).mockImplementation(async (id) => activeNotes.find((note) => note.id === id)!);
    writeNoteboxScopePreference(BOOK, 'this_import');
    render(<UnsortedQueue />);
    await screen.findByRole('status', { name: 'Import review progress' });
    fireEvent.click(screen.getByRole('button', { name: 'Select' }));
    const compareButton = screen.getByRole('button', { name: /Compare…/ }) as HTMLButtonElement;
    fireEvent.click(screen.getByRole('button', { name: 'Trial 1' }));
    expect(compareButton.disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Loose thought' }));
    fireEvent.click(compareButton);

    const dialog = await screen.findByRole('dialog', { name: 'Compare notes' });
    expect(await within(dialog).findByRole('region', { name: 'Trial 1' })).toBeTruthy();
    expect(within(dialog).getByRole('region', { name: 'Loose thought' })).toBeTruthy();
    fireEvent.click(within(dialog).getByRole('button', { name: 'Close' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(screen.getByText('2 selected')).toBeTruthy();
    expect(rowTitles()).toEqual(['Trial 1 again', 'Trial 1', 'Loose thought']);
  });

  it('offers a repeat\'s comparison on its row, and counts unresolved questions apart from sorting', async () => {
    vi.mocked(api.listOpenQuestions).mockResolvedValue([{
      id: 'q1', text: 'Which holds?', created_at: '2026-12-14T09:00:00Z', updated_at: '2026-12-14T09:00:00Z',
      first: { note_id: 'trial-1', title: 'Trial 1' }, second: { note_id: 'own', title: 'My own note' },
    }]);
    writeNoteboxScopePreference(BOOK, 'this_import');
    render(<UnsortedQueue />);
    expect(await screen.findByRole('button', { name: 'Compare pair: Trial 1 again' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Compare pair: Trial 1' })).toBeNull();
    const relation = document.querySelector('.possible-repeat')?.textContent;
    expect(relation).toBe('Different values · 10° and 20°With “My own note” · already in this book');
    fireEvent.click(await screen.findByRole('button', { name: '1 unresolved question' }));
    expect(useStore.getState().view).toBe('duplicate_review');
  });
});
