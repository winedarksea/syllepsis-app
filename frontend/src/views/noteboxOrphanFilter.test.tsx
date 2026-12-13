// The Notebox's "No incoming links or category" filter: core's orphan ids narrow the list, core's
// count shows in the Filters sheet, the count re-reads when the include flags change, and the
// filter counts toward the Filters badge (apart from the Orphan rule in Uncategorized).

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { noteboxBadgesApi } from '../lib/noteboxBadgesApi';
import { dropHeldListView } from '../lib/heldListViewStore';
import { useStore } from '../lib/store';
import type { BookConfig, BookInfo } from '../types';
import { unlockedNote } from '../editor/editorTestFixtures';
import { DEFAULT_NOTEBOX_FILTERS, activeNoteboxFilterCount } from './noteboxOptions';
import { memoryLocalStorage } from './noteboxTestFixtures';
import { UnsortedQueue } from './UnsortedQueue';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));

vi.mock('../lib/api', () => ({
  LIST_BODY_PREVIEW_MAX_CHARS: 240,
  api: { listNotePreviews: vi.fn(), sidebarSummary: vi.fn(), getBookConfig: vi.fn(), importBatches: vi.fn(async () => []) },
}));

vi.mock('../lib/placementApi', () => ({
  placementApi: { placementSuggestions: vi.fn(async () => []) },
}));

vi.mock('../lib/noteboxBadgesApi', () => ({
  noteboxBadgesApi: { noteboxBadges: vi.fn(async () => ({})), recordNoteOpen: vi.fn(), noteboxOrphans: vi.fn() },
}));

const ORPHAN_NOTE = unlockedNote({ id: 'note-orphan', title: 'Lonely note', sorted: false });
const LINKED_NOTE = unlockedNote({ id: 'note-linked', title: 'Linked note', sorted: false });

const ORPHAN_SUMMARY = { count: 1, note_ids: ['note-orphan'] };

beforeEach(() => {
  dropHeldListView();
  vi.stubGlobal('localStorage', memoryLocalStorage());
  useStore.setState({ view: 'unsorted', book: { path: '/books/open' } as BookInfo });
  vi.mocked(api.listNotePreviews).mockImplementation(async (visibility) => (
    visibility === 'active' ? [ORPHAN_NOTE, LINKED_NOTE] : []
  ));
  vi.mocked(api.getBookConfig).mockResolvedValue({ notebox_badges: { enabled: false } } as BookConfig);
  vi.mocked(noteboxBadgesApi.noteboxOrphans).mockReset();
  vi.mocked(noteboxBadgesApi.noteboxOrphans).mockResolvedValue(ORPHAN_SUMMARY);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function openFilters() {
  fireEvent.click(screen.getByRole('button', { name: 'Filters' }));
}

describe('Notebox orphan filter', () => {
  it('narrows the list to core\'s orphans and shows the count in the Filters sheet', async () => {
    render(<UnsortedQueue />);
    expect(await screen.findByText('Linked note')).toBeTruthy();

    openFilters();
    fireEvent.click(screen.getByLabelText('No incoming links or category (1)'));
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));

    expect(screen.getByText('Lonely note')).toBeTruthy();
    expect(screen.queryByText('Linked note')).toBeNull();
    expect(screen.getByRole('button', { name: /^Filters \(1\)/ })).toBeTruthy();
  });

  it('re-reads the count with the include flags the list was read with', async () => {
    render(<UnsortedQueue />);
    await screen.findByText('Linked note');
    expect(noteboxBadgesApi.noteboxOrphans).toHaveBeenLastCalledWith(false, false);

    openFilters();
    fireEvent.click(screen.getByLabelText('Include archived'));

    await waitFor(() => expect(noteboxBadgesApi.noteboxOrphans).toHaveBeenLastCalledWith(true, false));
  });

  it('counts the orphan filter as an active filter, and not by default', () => {
    expect(activeNoteboxFilterCount(DEFAULT_NOTEBOX_FILTERS)).toBe(0);
    expect(activeNoteboxFilterCount({ ...DEFAULT_NOTEBOX_FILTERS, orphansOnly: true })).toBe(1);
  });
});
