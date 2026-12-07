import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import type { SearchHit, SearchResults } from '../types';
import { SearchView } from './SearchView';

vi.mock('../lib/api', () => ({
  api: {
    search: vi.fn(),
    searchAcrossBooks: vi.fn(),
  },
}));

const SEARCH_PLACEHOLDER = 'Search your book — exact, keyword, and meaning…';

interface PendingSearch {
  promise: Promise<SearchResults>;
  resolve: (results: SearchResults) => void;
  reject: (error: unknown) => void;
}

// Each query gets its own controllable promise so tests choose the order responses land in.
const pendingSearchesByQuery = new Map<string, PendingSearch>();

function createPendingSearch(): PendingSearch {
  let resolve!: (results: SearchResults) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<SearchResults>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function pendingSearchFor(query: string): PendingSearch {
  const pending = pendingSearchesByQuery.get(query);
  if (!pending) throw new Error(`no pending search for query "${query}"`);
  return pending;
}

function searchHit(noteId: string, title: string): SearchHit {
  return {
    note_id: noteId,
    title,
    summary: '',
    snippet: '',
    categories: [],
    score: 1,
    ranking_signals: { exact: 1, bm25: 1, vector: 0, total: 1, vector_similarity: 0 },
    object_type: 'note',
    classification: 'note',
    updated: new Date().toISOString(),
    starred: false,
    body_len: 10,
    status: null,
    archived: false,
    marked_for_deletion_at: null,
  };
}

// Lets resolved promise callbacks (then/catch/finally) run before asserting that nothing changed.
async function flushPendingResponseCallbacks() {
  await act(() => new Promise<void>((resolve) => setTimeout(resolve, 0)));
}

function typeQuery(query: string) {
  fireEvent.change(screen.getByPlaceholderText(SEARCH_PLACEHOLDER), { target: { value: query } });
}

beforeEach(() => {
  pendingSearchesByQuery.clear();
  vi.mocked(api.search).mockReset();
  vi.mocked(api.searchAcrossBooks).mockReset();
  vi.mocked(api.search).mockImplementation((query: string) => {
    const pending = createPendingSearch();
    pendingSearchesByQuery.set(query, pending);
    return pending.promise;
  });
});

afterEach(() => {
  cleanup();
});

describe('SearchView', () => {
  it('keeps the newest results when an older search response arrives last', async () => {
    render(<SearchView />);

    typeQuery('alpha');
    await waitFor(() => expect(api.search).toHaveBeenCalledWith('alpha', expect.anything()));
    typeQuery('beta');
    await waitFor(() => expect(api.search).toHaveBeenCalledWith('beta', expect.anything()));

    pendingSearchFor('beta').resolve({ hits: [searchHit('beta-note', 'Beta Note')], facets: [] });
    expect(await screen.findByText('Beta Note')).toBeTruthy();

    pendingSearchFor('alpha').resolve({ hits: [searchHit('alpha-note', 'Alpha Note')], facets: [] });
    await flushPendingResponseCallbacks();

    expect(screen.getByText('Beta Note')).toBeTruthy();
    expect(screen.queryByText('Alpha Note')).toBeNull();
  });

  it('keeps showing the loading state while a newer search is still pending after an older one settles', async () => {
    render(<SearchView />);

    typeQuery('alpha');
    await waitFor(() => expect(api.search).toHaveBeenCalledWith('alpha', expect.anything()));
    typeQuery('beta');
    await waitFor(() => expect(api.search).toHaveBeenCalledWith('beta', expect.anything()));

    pendingSearchFor('alpha').resolve({ hits: [searchHit('alpha-note', 'Alpha Note')], facets: [] });
    await flushPendingResponseCallbacks();

    expect(screen.queryByText('Alpha Note')).toBeNull();
    expect(screen.getByText('Searching…')).toBeTruthy();
  });

  it('ignores an older search error that arrives after a newer search succeeded', async () => {
    render(<SearchView />);

    typeQuery('alpha');
    await waitFor(() => expect(api.search).toHaveBeenCalledWith('alpha', expect.anything()));
    typeQuery('beta');
    await waitFor(() => expect(api.search).toHaveBeenCalledWith('beta', expect.anything()));

    pendingSearchFor('beta').resolve({ hits: [searchHit('beta-note', 'Beta Note')], facets: [] });
    expect(await screen.findByText('Beta Note')).toBeTruthy();

    pendingSearchFor('alpha').reject(new Error('stale backend failure'));
    await flushPendingResponseCallbacks();

    expect(screen.queryByText(/stale backend failure/)).toBeNull();
    expect(screen.getByText('Beta Note')).toBeTruthy();
  });
});
