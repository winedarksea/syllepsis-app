// Back from the editor: Search shows the session it held (query, filters, results, scroll,
// focus on the opened hit) at once, asks nothing when nothing changed, and revalidates silently
// once when the book changed, holding a re-rank behind "Updated results" (the opened row is
// focused) and saying so once applied if the opened note no longer matches.

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { dropHeldListView, recordNoteSavedWhileListHeld } from '../lib/heldListViewStore';
import { unlockedNote } from '../editor/editorTestFixtures';
import { recordInvokedCommand } from '../lib/ipcWriteRevision';
import { DEFERRED_REVALIDATION_DELAY_MS } from '../lib/bookChangeMarks';
import { searchHit } from '../test/searchHitFixture';
import type { BookInfo, SearchHit, SearchResults } from '../types';
import { OPENED_HIT_NO_LONGER_MATCHES_MESSAGE, SearchView } from './SearchView';
import { UPDATED_RESULTS_PILL_LABEL } from './search/SearchStatusSlot';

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
const HITS: SearchHit[] = [
  searchHit('note-a', 'Alpha insulation'),
  searchHit('note-b', 'Beta insulation'),
  searchHit('note-c', 'Gamma insulation'),
];
const RESTORED_SCROLL_TOP = 96;
/** Past the deferred revalidation and its idle wait (jsdom has no requestIdleCallback). */
const REVALIDATION_SETTLE_MS = DEFERRED_REVALIDATION_DELAY_MS + 200;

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

function rowTitles(): string[] {
  return [...document.querySelectorAll('.sv-hit .list-row__title')].map((title) => title.textContent ?? '');
}

function rowFor(title: string): HTMLElement {
  return screen.getByRole('button', { name: title });
}

async function waitPastDeferredRevalidation() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, REVALIDATION_SETTLE_MS));
  });
}

/** Search "insulation", open the hit titled `openTitle`, and leave for the editor. */
async function searchThenOpenHit(openTitle: string) {
  const view = render(<SearchView />);
  fireEvent.change(screen.getByPlaceholderText(SEARCH_PLACEHOLDER), { target: { value: 'insulation' } });
  await screen.findByText(openTitle);
  fireEvent.click(rowFor(openTitle));
  view.unmount();
}

describe('SearchView held across an editor visit', () => {
  it('restores query, filters, results, scroll, and focus on the opened hit without searching again', async () => {
    const view = render(<SearchView />);
    fireEvent.change(screen.getByPlaceholderText(SEARCH_PLACEHOLDER), { target: { value: 'insulation' } });
    fireEvent.click(screen.getByRole('button', { name: /^Filters/ }));
    fireEvent.click(screen.getByLabelText('Starred only'));
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    await waitFor(() => expect(api.search).toHaveBeenCalledWith('insulation', expect.objectContaining({ starred_only: true })));
    await screen.findByText('Beta insulation');
    const scrollContainer = rowFor('Beta insulation').closest('.sv-body')!;
    scrollContainer.scrollTop = RESTORED_SCROLL_TOP;
    fireEvent.scroll(scrollContainer);
    fireEvent.click(rowFor('Beta insulation'));
    expect(openEditor).toHaveBeenCalledWith('note-b', 'read');
    const searchesBeforeLeaving = vi.mocked(api.search).mock.calls.length;
    view.unmount();

    render(<SearchView />);
    expect(screen.getByPlaceholderText<HTMLInputElement>(SEARCH_PLACEHOLDER).value).toBe('insulation');
    expect(screen.getByRole('button', { name: 'Remove filter: Starred only' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Filters (1)' })).toBeTruthy();
    // The Filters dialog is not part of the session: Back lands on the results.
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByText('Alpha insulation')).toBeTruthy();
    expect(rowFor('Beta insulation').closest('.sv-body')?.scrollTop).toBe(RESTORED_SCROLL_TOP);
    await waitFor(() => expect(document.activeElement).toBe(rowFor('Beta insulation')));
    await waitPastDeferredRevalidation();
    expect(api.search).toHaveBeenCalledTimes(searchesBeforeLeaving);
  });

  it('revalidates silently with exactly one request when the book changed', async () => {
    await searchThenOpenHit('Beta insulation');
    const searchesBeforeReturn = vi.mocked(api.search).mock.calls.length;
    recordInvokedCommand('update_note');
    vi.mocked(api.search).mockImplementation(async () => ({
      hits: [...HITS, searchHit('note-d', 'Delta insulation')], facets: [],
    }));

    render(<SearchView />);
    expect(screen.getByText('Beta insulation')).toBeTruthy();
    expect(await screen.findByText('Delta insulation', {}, { timeout: REVALIDATION_SETTLE_MS + 1000 })).toBeTruthy();
    expect(screen.queryByText('Searching…')).toBeNull();
    await waitPastDeferredRevalidation();
    expect(api.search).toHaveBeenCalledTimes(searchesBeforeReturn + 1);
    expect(document.activeElement).toBe(rowFor('Beta insulation'));
    expect(screen.queryByText(OPENED_HIT_NO_LONGER_MATCHES_MESSAGE)).toBeNull();
  });

  it('focuses the nearest result and says why when the opened hit no longer matches', async () => {
    await searchThenOpenHit('Beta insulation');
    recordInvokedCommand('update_note');
    vi.mocked(api.search).mockImplementation(async () => ({
      hits: HITS.filter((hit) => hit.note_id !== 'note-b'), facets: [],
    }));

    render(<SearchView />);
    const pill = await screen.findByRole('button', { name: UPDATED_RESULTS_PILL_LABEL }, { timeout: REVALIDATION_SETTLE_MS + 1000 });
    // Held: the focused row stays put until the user asks for the update.
    expect(rowFor('Beta insulation')).toBeTruthy();
    expect(screen.queryByText(OPENED_HIT_NO_LONGER_MATCHES_MESSAGE)).toBeNull();
    fireEvent.click(pill);
    expect(await screen.findByText(OPENED_HIT_NO_LONGER_MATCHES_MESSAGE)).toBeTruthy();
    expect(screen.getByText(OPENED_HIT_NO_LONGER_MATCHES_MESSAGE).getAttribute('role')).toBe('status');
    expect(screen.queryByText('Beta insulation')).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(rowFor('Gamma insulation')));
  });

  it('holds a revalidation that re-ranks the rows behind "Updated results", focus following the opened note', async () => {
    await searchThenOpenHit('Beta insulation');
    recordInvokedCommand('update_note');
    vi.mocked(api.search).mockImplementation(async () => ({ hits: [HITS[2], HITS[1], HITS[0]], facets: [] }));

    render(<SearchView />);
    const pill = await screen.findByRole('button', { name: UPDATED_RESULTS_PILL_LABEL }, { timeout: REVALIDATION_SETTLE_MS + 1000 });
    expect(rowTitles()).toEqual(['Alpha insulation', 'Beta insulation', 'Gamma insulation']);
    expect(document.activeElement).toBe(rowFor('Beta insulation'));

    fireEvent.click(pill);
    await waitFor(() => expect(rowTitles()).toEqual(['Gamma insulation', 'Beta insulation', 'Alpha insulation']));
    expect(rowFor('Beta insulation').closest('li')?.className).toContain('sv-hit-row--highlighted');
    expect(screen.queryByText(OPENED_HIT_NO_LONGER_MATCHES_MESSAGE)).toBeNull();
  });

  it('starts fresh after the held session was dropped (another view was visited)', async () => {
    await searchThenOpenHit('Beta insulation');
    dropHeldListView();

    render(<SearchView />);
    expect(screen.getByPlaceholderText<HTMLInputElement>(SEARCH_PLACEHOLDER).value).toBe('');
    expect(screen.queryByText('Beta insulation')).toBeNull();
  });

  it('shows a note saved in the editor with its new title at once', async () => {
    await searchThenOpenHit('Beta insulation');
    recordNoteSavedWhileListHeld(unlockedNote({ id: 'note-b', title: 'Beta renamed', body: 'body' }));

    render(<SearchView />);
    expect(rowFor('Beta renamed')).toBeTruthy();
    expect(screen.queryByText('Beta insulation')).toBeNull();
  });

  it('cancels the pending revalidation when the user searches again, never leaving "Searching…" stuck', async () => {
    await searchThenOpenHit('Beta insulation');
    recordInvokedCommand('update_note');
    const searchesBeforeReturn = vi.mocked(api.search).mock.calls.length;
    let resolveUserSearch: (results: SearchResults) => void = () => {};
    vi.mocked(api.search).mockImplementation((query, _filter, options) => {
      if (query !== 'roof') return Promise.resolve({ hits: HITS, facets: [] });
      // The text-only preview never answers, so only the full search can end the loading state.
      if (options?.lexicalOnly) return new Promise(() => {});
      return new Promise((resolve) => { resolveUserSearch = resolve; });
    });

    render(<SearchView />);
    fireEvent.change(screen.getByPlaceholderText(SEARCH_PLACEHOLDER), { target: { value: 'roof' } });
    // The user's search is still in flight when the revalidation would have run.
    await waitPastDeferredRevalidation();
    expect(screen.getByText('Searching…')).toBeTruthy();
    // Only the user's search (and its text-only preview): no revalidation of "insulation".
    expect(vi.mocked(api.search).mock.calls.slice(searchesBeforeReturn).map(([query]) => query).every((query) => query === 'roof'))
      .toBe(true);

    await act(async () => { resolveUserSearch({ hits: [searchHit('note-r', 'Roof notes')], facets: [] }); });
    expect(await screen.findByText('Roof notes')).toBeTruthy();
    expect(screen.queryByText('Searching…')).toBeNull();
  });
});
