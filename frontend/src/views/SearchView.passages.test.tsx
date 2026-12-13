// "Open here" on a search passage: the editor gets the passage to land on, and Back (the held
// session the reading trail returns to) focuses that same passage.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { dropHeldListView } from '../lib/heldListViewStore';
import { searchHit } from '../test/searchHitFixture';
import type { BookInfo, SearchHitPassage } from '../types';
import { SearchView } from './SearchView';

vi.mock('../lib/api', () => ({
  api: {
    search: vi.fn(),
    prepareSearch: vi.fn(async () => undefined),
    searchAcrossBooks: vi.fn(),
    relatedNotes: vi.fn(async () => []),
  },
}));

const SEARCH_PLACEHOLDER = 'Search your book — exact, keyword, and meaning…';
const QUERY = 'mounting angle';
const PASSAGES: SearchHitPassage[] = [
  { heading: 'Trial 14', excerpt: 'Its mounting angle slipped.', quote: 'Its mounting angle slipped.', match_kind: 'literal' },
  { heading: 'Trial 17', excerpt: 'Checked the mounting angle again.', quote: 'Checked the mounting angle again.', match_kind: 'literal' },
];
const HITS = [searchHit('pilot', 'Pilot notes'), searchHit('journal', 'Journal', { passages: PASSAGES })];

const openEditor = vi.fn();

beforeEach(() => {
  dropHeldListView();
  openEditor.mockReset();
  useStore.setState({ view: 'search', book: { path: '/books/open' } as BookInfo, openEditor });
  vi.mocked(api.search).mockReset();
  vi.mocked(api.search).mockImplementation(async () => ({ hits: HITS, facets: [] }));
});

afterEach(() => {
  cleanup();
});

describe('SearchView passages', () => {
  it('opens the second passage in Read with its landing, and Back focuses that passage', async () => {
    const view = render(<SearchView />);
    fireEvent.change(screen.getByPlaceholderText(SEARCH_PLACEHOLDER), { target: { value: QUERY } });
    fireEvent.click(await screen.findByRole('button', { name: 'Open here: Trial 17' }));
    expect(openEditor).toHaveBeenCalledWith('journal', 'read', {
      passageLanding: { quote: PASSAGES[1].quote, heading: 'Trial 17', findPattern: QUERY },
    });
    view.unmount();

    render(<SearchView />);
    expect(screen.getByPlaceholderText<HTMLInputElement>(SEARCH_PLACEHOLDER).value).toBe(QUERY);
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Open here: Trial 17' })));
    expect(screen.getByRole('button', { name: 'Journal' }).closest('li')?.className).toContain('sv-hit-row--highlighted');
  });

  it('opens the note at the top from its title', async () => {
    render(<SearchView />);
    fireEvent.change(screen.getByPlaceholderText(SEARCH_PLACEHOLDER), { target: { value: QUERY } });
    fireEvent.click(await screen.findByRole('button', { name: 'Journal' }));
    expect(openEditor).toHaveBeenCalledWith('journal', 'read');
  });
});
