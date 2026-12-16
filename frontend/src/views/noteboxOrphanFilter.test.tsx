// The Notebox's "No incoming links or category" filter: core's orphan ids narrow the list, core's
// count shows in the Filters sheet for the current scope, the summary is asked for only while the
// sheet is open or the filter is on, re-reads when the include flags change, and the filter counts
// toward the Filters badge (apart from the Orphan rule in Uncategorized).

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { noteboxBadgesApi } from '../lib/noteboxBadgesApi';
import { dropHeldListView } from '../lib/heldListViewStore';
import { useStore } from '../lib/store';
import type { BookConfig, BookInfo } from '../types';
import { unlockedNote } from '../editor/editorTestFixtures';
import { DEFAULT_NOTEBOX_FILTERS, activeNoteboxFilterCount } from './noteboxOptions';
import { writeNoteboxScopePreference } from './noteboxScopePreference';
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
  noteboxBadgesApi: { noteboxBadges: vi.fn(async () => ({})), recordNoteOpen: vi.fn(), noteboxOrphans: vi.fn(),
    noteboxOftenOpened: vi.fn(async () => ({ note_ids: ['note-linked'], min_opens: 8, window_days: 30 })) },
}));

const ORPHAN_NOTE = unlockedNote({ id: 'note-orphan', title: 'Lonely note', sorted: false });
const LINKED_NOTE = unlockedNote({ id: 'note-linked', title: 'Linked note', sorted: false });
// Filed in the book, so outside To place, but still an orphan core counts in Recent.
const FILED_ORPHAN_NOTE = unlockedNote({ id: 'note-filed-orphan', title: 'Filed orphan', sorted: true });

const ORPHAN_SUMMARY = { count: 1, note_ids: ['note-orphan'] };
const ALL_SCOPES_ORPHAN_SUMMARY = { count: 2, note_ids: ['note-filed-orphan', 'note-orphan'] };

beforeEach(() => {
  dropHeldListView();
  vi.stubGlobal('localStorage', memoryLocalStorage());
  useStore.setState({ view: 'unsorted', book: { path: '/books/open' } as BookInfo });
  vi.mocked(api.listNotePreviews).mockImplementation(async (visibility) => (
    visibility === 'active' ? [ORPHAN_NOTE, LINKED_NOTE, FILED_ORPHAN_NOTE] : []
  ));
  vi.mocked(api.getBookConfig).mockResolvedValue({ notebox_badges: { enabled: false } } as BookConfig);
  vi.mocked(noteboxBadgesApi.noteboxOrphans).mockReset();
  vi.mocked(noteboxBadgesApi.noteboxOftenOpened).mockClear();
  vi.mocked(noteboxBadgesApi.noteboxOrphans).mockResolvedValue(ORPHAN_SUMMARY);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function openFilters() {
  fireEvent.click(screen.getByRole('button', { name: /^Filters/ }));
}

describe('Notebox orphan filter', () => {
  it('does not ask core for the orphan summary on a plain Notebox open', async () => {
    render(<UnsortedQueue />);
    expect(await screen.findByText('Linked note')).toBeTruthy();

    expect(noteboxBadgesApi.noteboxOrphans).not.toHaveBeenCalled();
  });

  it('asks core for the summary once the Filters sheet opens', async () => {
    render(<UnsortedQueue />);
    await screen.findByText('Linked note');

    openFilters();

    await waitFor(() => expect(noteboxBadgesApi.noteboxOrphans).toHaveBeenCalledWith(false, false));
  });

  it('narrows the list to core\'s orphans and shows the count in the Filters sheet', async () => {
    render(<UnsortedQueue />);
    expect(await screen.findByText('Linked note')).toBeTruthy();

    openFilters();
    fireEvent.click(await screen.findByLabelText('No incoming links or category (1)'));
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));

    expect(screen.getByText('Lonely note')).toBeTruthy();
    expect(screen.queryByText('Linked note')).toBeNull();
    expect(screen.getByRole('button', { name: /^Filters \(1\)/ })).toBeTruthy();
  });

  it('re-reads the count with the include flags the sheet was opened with', async () => {
    render(<UnsortedQueue />);
    await screen.findByText('Linked note');

    openFilters();
    await waitFor(() => expect(noteboxBadgesApi.noteboxOrphans).toHaveBeenLastCalledWith(false, false));
    fireEvent.click(screen.getByLabelText('Include archived'));

    await waitFor(() => expect(noteboxBadgesApi.noteboxOrphans).toHaveBeenLastCalledWith(true, false));
  });

  it('counts only the orphans in the current scope, not the whole book', async () => {
    // Core's summary covers Recent's notes; To place holds just the unfiled orphan.
    vi.mocked(noteboxBadgesApi.noteboxOrphans).mockResolvedValue(ALL_SCOPES_ORPHAN_SUMMARY);
    writeNoteboxScopePreference(useStore.getState().book, 'to_place');
    render(<UnsortedQueue />);
    await screen.findByText('Lonely note');

    openFilters();

    expect(await screen.findByLabelText('No incoming links or category (1)')).toBeTruthy();
    expect(screen.queryByLabelText('No incoming links or category (2)')).toBeNull();
  });

  it('counts every orphan core lists when the scope is Recent', async () => {
    vi.mocked(noteboxBadgesApi.noteboxOrphans).mockResolvedValue(ALL_SCOPES_ORPHAN_SUMMARY);
    render(<UnsortedQueue />);
    await screen.findByText('Filed orphan');

    openFilters();

    expect(await screen.findByLabelText('No incoming links or category (2)')).toBeTruthy();
  });

  it('lists the notes opened often on this device, naming the threshold core used', async () => {
    render(<UnsortedQueue />);
    await screen.findByText('Linked note');
    expect(noteboxBadgesApi.noteboxOftenOpened).not.toHaveBeenCalled();

    openFilters();
    fireEvent.click(await screen.findByLabelText('Often opened on this device (8+ times in 30 days)'));
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));

    expect(screen.getByText('Linked note')).toBeTruthy();
    expect(screen.queryByText('Lonely note')).toBeNull();
    expect(screen.getByRole('button', { name: /^Filters \(1\)/ })).toBeTruthy();
  });

  it('counts the orphan filter as an active filter, and not by default', () => {
    expect(activeNoteboxFilterCount(DEFAULT_NOTEBOX_FILTERS)).toBe(0);
    expect(activeNoteboxFilterCount({ ...DEFAULT_NOTEBOX_FILTERS, orphansOnly: true })).toBe(1);
  });
});
