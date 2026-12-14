import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { dropHeldListView } from '../lib/heldListViewStore';
import type { SearchHit, SearchResults } from '../types';
import { searchHit } from '../test/searchHitFixture';
import { SEARCH_RESULTS_WINDOW_SIZE, SearchView } from './SearchView';
import { LEXICAL_PREVIEW_DELAY_MS, SEARCH_DEBOUNCE_MS } from './search/useSearchRequests';

vi.mock('../lib/api', () => ({
  api: {
    search: vi.fn(),
    prepareSearch: vi.fn(async () => undefined),
    getBookConfig: vi.fn(async () => ({ search: { max_passages_per_hit: 2 } })),
    searchAcrossBooks: vi.fn(),
    relatedNotes: vi.fn(async () => []),
  },
}));

const SEARCH_PLACEHOLDER = 'Search this book';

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

// Lets resolved promise callbacks (then/catch/finally) run before asserting that nothing changed.
async function flushPendingResponseCallbacks() {
  await act(() => new Promise<void>((resolve) => setTimeout(resolve, 0)));
}

function typeQuery(query: string) {
  fireEvent.change(screen.getByPlaceholderText(SEARCH_PLACEHOLDER), { target: { value: query } });
}

beforeEach(() => {
  dropHeldListView();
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
  it('asks the backend to prepare search when it opens and when the search box gets focus', () => {
    vi.mocked(api.prepareSearch).mockClear();
    render(<SearchView />);
    const callsAtOpen = vi.mocked(api.prepareSearch).mock.calls.length;
    expect(callsAtOpen).toBeGreaterThanOrEqual(1);

    const input = screen.getByPlaceholderText(SEARCH_PLACEHOLDER);
    fireEvent.blur(input);
    fireEvent.focus(input);
    expect(vi.mocked(api.prepareSearch).mock.calls.length).toBe(callsAtOpen + 1);
    expect(api.search).not.toHaveBeenCalled();
  });

  it('drops a superseded search\'s pending text-only preview', () => {
    vi.useFakeTimers();
    try {
      render(<SearchView />);
      typeQuery('alpha');
      act(() => { vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS); });
      expect(api.search).toHaveBeenCalledWith('alpha', expect.anything());
      typeQuery('beta');
      act(() => { vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS); });
      expect(api.search).toHaveBeenCalledWith('beta', expect.anything());
      act(() => { vi.advanceTimersByTime(LEXICAL_PREVIEW_DELAY_MS * 2); });
      expect(api.search).not.toHaveBeenCalledWith('alpha', expect.anything(), { lexicalOnly: true });
      expect(api.search).toHaveBeenCalledWith('beta', expect.anything(), { lexicalOnly: true });
    } finally {
      vi.useRealTimers();
    }
  });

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

// jsdom has no IntersectionObserver; the reveal sentinel only needs one to exist.
class InertIntersectionObserver {
  observe() {}
  disconnect() {}
}

function rowFor(title: string): HTMLElement {
  return screen.getByRole('button', { name: title });
}

describe('SearchView results interaction', () => {
  const openEditor = vi.fn();

  function answerEverySearchWith(hits: SearchHit[]) {
    vi.mocked(api.search).mockImplementation(async () => ({ hits, facets: [] }));
  }

  async function searchFor(query: string, firstTitle: string) {
    render(<SearchView />);
    typeQuery(query);
    await screen.findByText(firstTitle);
  }

  beforeEach(() => {
    openEditor.mockReset();
    useStore.setState({ openEditor });
    vi.stubGlobal('IntersectionObserver', InertIntersectionObserver);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('opens a hit in Read mode on a single click', async () => {
    answerEverySearchWith([searchHit('n1', 'Gravity notes')]);
    await searchFor('gravity', 'Gravity notes');
    fireEvent.click(rowFor('Gravity notes'));
    expect(openEditor).toHaveBeenCalledWith('n1', 'read');
  });

  it('moves the highlight with the arrow keys from the search box and opens it on Enter', async () => {
    answerEverySearchWith([searchHit('n1', 'First hit'), searchHit('n2', 'Second hit')]);
    await searchFor('hit', 'First hit');
    const input = screen.getByPlaceholderText(SEARCH_PLACEHOLDER);

    fireEvent.keyDown(input, { key: 'ArrowDown' });
    await waitFor(() => expect(document.activeElement).toBe(rowFor('First hit')));
    fireEvent.keyDown(rowFor('First hit'), { key: 'ArrowDown' });
    await waitFor(() => expect(document.activeElement).toBe(rowFor('Second hit')));
    expect(rowFor('Second hit').closest('li')?.className).toContain('sv-hit-row--highlighted');
    expect(rowFor('Second hit').tabIndex).toBe(0);
    expect(rowFor('First hit').tabIndex).toBe(-1);

    fireEvent.keyDown(rowFor('Second hit'), { key: 'Enter' });
    expect(openEditor).toHaveBeenCalledWith('n2', 'read');

    fireEvent.keyDown(rowFor('Second hit'), { key: 'ArrowUp' });
    await waitFor(() => expect(document.activeElement).toBe(rowFor('First hit')));
    fireEvent.keyDown(rowFor('First hit'), { key: 'ArrowUp' });
    expect(document.activeElement).toBe(input);
  });

  it('extends the shown window when the arrow keys move past it', async () => {
    const hits = Array.from({ length: SEARCH_RESULTS_WINDOW_SIZE + 5 }, (_, index) => searchHit(`n${index}`, `Hit ${index}`));
    answerEverySearchWith(hits);
    await searchFor('hit', 'Hit 0');
    const lastShownTitle = `Hit ${SEARCH_RESULTS_WINDOW_SIZE - 1}`;
    const firstHiddenTitle = `Hit ${SEARCH_RESULTS_WINDOW_SIZE}`;
    expect(screen.queryByText(firstHiddenTitle)).toBeNull();

    act(() => rowFor(lastShownTitle).focus());
    fireEvent.keyDown(rowFor(lastShownTitle), { key: 'ArrowDown' });
    await waitFor(() => expect(document.activeElement).toBe(rowFor(firstHiddenTitle)));
  });

  it('removes the Archived filter from its chip', async () => {
    answerEverySearchWith([searchHit('n1', 'Gravity notes')]);
    await searchFor('gravity', 'Gravity notes');
    fireEvent.click(screen.getByRole('button', { name: /^Filters/ }));
    fireEvent.change(screen.getByLabelText('Visibility'), { target: { value: 'archived' } });
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    await waitFor(() => expect(api.search).toHaveBeenLastCalledWith('gravity', expect.objectContaining({ visibility: 'archived' })));

    fireEvent.click(screen.getByRole('button', { name: 'Remove filter: Archived' }));
    expect(screen.queryByRole('button', { name: 'Remove filter: Archived' })).toBeNull();
    await waitFor(() => expect(api.search).toHaveBeenLastCalledWith('gravity', expect.objectContaining({ visibility: 'active' })));
  });

  it('shows a Trash chip in sentence case', async () => {
    answerEverySearchWith([]);
    render(<SearchView />);
    fireEvent.click(screen.getByRole('button', { name: /^Filters/ }));
    fireEvent.change(screen.getByLabelText('Visibility'), { target: { value: 'trash' } });
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    expect(screen.getByRole('button', { name: 'Remove filter: Trash' })).toBeTruthy();
  });

  it('says no notes match the query, offering to clear active filters', async () => {
    answerEverySearchWith([]);
    render(<SearchView />);
    fireEvent.click(screen.getByRole('button', { name: /^Filters/ }));
    fireEvent.click(screen.getByLabelText('Starred only'));
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    typeQuery('nothing here');
    expect(await screen.findByText('No notes match “nothing here”')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Clear filters' }));
    await waitFor(() => expect(api.search).toHaveBeenLastCalledWith('nothing here', expect.objectContaining({ starred_only: false })));
    expect(screen.queryByRole('button', { name: 'Clear filters' })).toBeNull();
  });
});
