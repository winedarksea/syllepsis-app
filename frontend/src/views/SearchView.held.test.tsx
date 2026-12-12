// Back from the editor: Search shows the session it held (query, filters, panel, results, scroll,
// focus on the opened hit) at once, asks nothing when nothing changed, and revalidates silently
// once when the book changed, saying so if the opened note no longer matches.

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { dropHeldListView } from '../lib/heldListViewStore';
import { recordInvokedCommand } from '../lib/ipcWriteRevision';
import { DEFERRED_REVALIDATION_DELAY_MS } from '../lib/bookChangeMarks';
import { searchHit } from '../test/searchHitFixture';
import type { BookInfo, SearchHit } from '../types';
import { OPENED_HIT_NO_LONGER_MATCHES_MESSAGE, SearchView } from './SearchView';

vi.mock('../lib/api', () => ({
  api: {
    search: vi.fn(),
    searchAcrossBooks: vi.fn(),
    relatedNotes: vi.fn(async () => []),
  },
}));

const SEARCH_PLACEHOLDER = 'Search your book — exact, keyword, and meaning…';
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
  it('restores query, filters, panel, results, scroll, and focus on the opened hit without searching again', async () => {
    const view = render(<SearchView />);
    fireEvent.change(screen.getByPlaceholderText(SEARCH_PLACEHOLDER), { target: { value: 'insulation' } });
    fireEvent.click(screen.getByRole('button', { name: /^Filters/ }));
    fireEvent.click(screen.getByLabelText('Starred only'));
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
    expect(screen.getByLabelText<HTMLInputElement>('Starred only').checked).toBe(true);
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
    expect(await screen.findByText(OPENED_HIT_NO_LONGER_MATCHES_MESSAGE, {}, { timeout: REVALIDATION_SETTLE_MS + 1000 }))
      .toBeTruthy();
    expect(screen.getByText(OPENED_HIT_NO_LONGER_MATCHES_MESSAGE).getAttribute('role')).toBe('status');
    expect(screen.queryByText('Beta insulation')).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(rowFor('Gamma insulation')));
  });

  it('starts fresh after the held session was dropped (another view was visited)', async () => {
    await searchThenOpenHit('Beta insulation');
    dropHeldListView();

    render(<SearchView />);
    expect(screen.getByPlaceholderText<HTMLInputElement>(SEARCH_PLACEHOLDER).value).toBe('');
    expect(screen.queryByText('Beta insulation')).toBeNull();
  });
});
