// Notebox badges: fetched in one batch for the visible cards and shown in each card's header with
// a tooltip; nothing is asked for while `notebox_badges.enabled` is off.

import { cleanup, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { noteboxBadgesApi } from '../lib/noteboxBadgesApi';
import { dropHeldListView } from '../lib/heldListViewStore';
import { useStore } from '../lib/store';
import type { BookConfig, BookInfo, NoteboxBadgesConfig } from '../types';
import { UnsortedQueue } from './UnsortedQueue';
import { writeNoteboxScopePreference } from './noteboxScopePreference';
import { memoryLocalStorage } from './noteboxTestFixtures';
import { unlockedNote } from '../editor/editorTestFixtures';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));

vi.mock('../lib/api', () => ({
  LIST_BODY_PREVIEW_MAX_CHARS: 240,
  api: { listNotePreviews: vi.fn(), sidebarSummary: vi.fn(), getBookConfig: vi.fn(), importBatches: vi.fn(async () => []) },
}));

vi.mock('../lib/placementApi', () => ({
  placementApi: { placementSuggestions: vi.fn(async () => []) },
}));

vi.mock('../lib/noteboxBadgesApi', () => ({
  noteboxBadgesApi: {
    noteboxBadges: vi.fn(),
    recordNoteOpen: vi.fn(),
    noteboxOrphans: vi.fn(async () => ({ count: 0, note_ids: [] })),
    noteboxOftenOpened: vi.fn(),
  },
}));

const ORPHAN_NOTE = unlockedNote({ id: 'note-orphan', title: 'Lonely note', sorted: false });
const EVERGREEN_NOTE = unlockedNote({ id: 'note-evergreen', title: 'Favourite note', sorted: false });
const PLAIN_NOTE = unlockedNote({ id: 'note-plain', title: 'Plain note', sorted: false });

function bookConfigWithBadges(overrides: Partial<NoteboxBadgesConfig> = {}): BookConfig {
  return {
    placement: { suggestion_batch_note_limit: 100 },
    notebox_badges: {
      enabled: true, dusty_after_days: 730, evergreen_min_opens: 8, evergreen_window_days: 30, ...overrides,
    },
  } as BookConfig;
}

function cardFor(title: string): HTMLElement {
  return screen.getByText(title).closest('li') as HTMLElement;
}

beforeEach(() => {
  dropHeldListView();
  useStore.setState({ view: 'unsorted', book: { path: '/books/open' } as BookInfo });
  vi.mocked(api.listNotePreviews).mockResolvedValue([ORPHAN_NOTE, EVERGREEN_NOTE, PLAIN_NOTE]);
  vi.mocked(api.getBookConfig).mockResolvedValue(bookConfigWithBadges());
  vi.mocked(noteboxBadgesApi.noteboxBadges).mockReset();
  vi.mocked(noteboxBadgesApi.noteboxBadges).mockResolvedValue({
    'note-orphan': ['Orphan', 'Dusty'],
    'note-evergreen': ['Evergreen'],
    'note-plain': [],
  });
});

afterEach(() => {
  cleanup();
});

describe('UnsortedQueue badges', () => {
  it('renders each card\'s badges with an explanatory tooltip from one batched request', async () => {
    render(<UnsortedQueue />);

    // Recent lists every note, so it carries no Orphan mark (the Filters option finds them).
    expect(await within(await waitFor(() => cardFor('Lonely note'))).findByText('Dusty')).toBeTruthy();
    expect(within(cardFor('Lonely note')).queryByText('Orphan')).toBeNull();
    expect(within(cardFor('Lonely note')).getByText('Dusty').getAttribute('title'))
      .toBe('Not edited, or opened on this device, for more than 730 days.');
    // Evergreen only counts opens here, so it is a filter, not a mark on the row.
    expect(within(cardFor('Favourite note')).queryByText('Evergreen')).toBeNull();
    expect(within(cardFor('Plain note')).queryByText(/Orphan|Dusty|Evergreen/)).toBeNull();

    expect(noteboxBadgesApi.noteboxBadges).toHaveBeenCalledTimes(1);
    expect([...vi.mocked(noteboxBadgesApi.noteboxBadges).mock.calls[0][0]].sort())
      .toEqual(['note-evergreen', 'note-orphan', 'note-plain']);
  });

  it('asks for nothing while badges are turned off', async () => {
    vi.mocked(api.getBookConfig).mockResolvedValue(bookConfigWithBadges({ enabled: false }));
    render(<UnsortedQueue />);

    expect(await screen.findByText('Lonely note')).toBeTruthy();
    await waitFor(() => expect(api.getBookConfig).toHaveBeenCalled());
    expect(noteboxBadgesApi.noteboxBadges).not.toHaveBeenCalled();
    expect(screen.queryByText('Orphan')).toBeNull();
  });

  describe('outside Recent', () => {
    beforeEach(() => vi.stubGlobal('localStorage', memoryLocalStorage()));
    afterEach(() => vi.unstubAllGlobals());

    it('shows the Orphan badge with its explanation in To place', async () => {
      writeNoteboxScopePreference(useStore.getState().book, 'to_place');
      render(<UnsortedQueue />);

      const orphanBadge = await within(await waitFor(() => cardFor('Lonely note'))).findByText('Orphan');
      expect(orphanBadge.getAttribute('title')).toBe('No other note links here, and it has no category.');
    });
  });
});
