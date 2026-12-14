// Rows stay still while a search settles: progress in the fixed status slot, full results that
// re-rank a text-only preview held behind "Updated results" while the user is on a row, the
// highlight following its note, a press on a stale row doing nothing, and held results kept
// across an editor visit.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { dropHeldListView } from '../lib/heldListViewStore';
import { searchHit } from '../test/searchHitFixture';
import type { BookInfo, SearchResults } from '../types';
import { SEARCH_THIS_BOOK_PLACEHOLDER, SearchView } from './SearchView';
import {
  SEARCHING_STATUS_TEXT, TEXT_MATCHES_STATUS_TEXT, UPDATED_RESULTS_PILL_LABEL,
} from './search/SearchStatusSlot';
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

/** Past the debounce and the preview delay, with room for the mocked responses to land. */
const PREVIEW_SHOWN_TIMEOUT_MS = SEARCH_DEBOUNCE_MS + LEXICAL_PREVIEW_DELAY_MS + 1000;

const ALPHA = searchHit('note-a', 'Alpha trial');
const BETA = searchHit('note-b', 'Beta trial');
const PREVIEW: SearchResults = { hits: [ALPHA, BETA], facets: [] };
const REVERSED: SearchResults = { hits: [BETA, ALPHA], facets: [] };

class InertIntersectionObserver {
  observe() {}
  disconnect() {}
}

const openEditor = vi.fn();
let resolveFullSearch: (results: SearchResults) => void = () => {};

beforeEach(() => {
  dropHeldListView();
  openEditor.mockReset();
  useStore.setState({ openEditor });
  vi.stubGlobal('IntersectionObserver', InertIntersectionObserver);
  vi.mocked(api.search).mockReset();
  // The text-only preview answers at once; the full search waits for the test.
  vi.mocked(api.search).mockImplementation((_query, _filter, options) => {
    if (options?.lexicalOnly) return Promise.resolve(PREVIEW);
    return new Promise((resolve) => { resolveFullSearch = resolve; });
  });
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function rowTitles(): string[] {
  return [...document.querySelectorAll('.sv-hit .list-row__title')].map((title) => title.textContent ?? '');
}

function rowFor(title: string): HTMLElement {
  return screen.getByRole('button', { name: title });
}

async function searchUntilPreviewShown() {
  render(<SearchView />);
  fireEvent.change(screen.getByPlaceholderText(SEARCH_THIS_BOOK_PLACEHOLDER), { target: { value: 'trial' } });
  await screen.findByText(TEXT_MATCHES_STATUS_TEXT, {}, { timeout: PREVIEW_SHOWN_TIMEOUT_MS });
}

describe('SearchView stable results', () => {
  it('says "Searching…" in the status slot until text matches show, then says related notes are loading', async () => {
    render(<SearchView />);
    const slot = document.querySelector('.sv-status-slot');
    expect(slot).toBeTruthy();
    fireEvent.change(screen.getByPlaceholderText(SEARCH_THIS_BOOK_PLACEHOLDER), { target: { value: 'trial' } });
    expect(await screen.findByText(SEARCHING_STATUS_TEXT, {}, { timeout: PREVIEW_SHOWN_TIMEOUT_MS })).toBeTruthy();
    expect(await screen.findByText(TEXT_MATCHES_STATUS_TEXT, {}, { timeout: PREVIEW_SHOWN_TIMEOUT_MS })).toBeTruthy();
    // The same slot element throughout: progress never inserts a block above the rows.
    expect(document.querySelector('.sv-status-slot')).toBe(slot);

    resolveFullSearch(REVERSED);
    await waitFor(() => expect(screen.queryByText(TEXT_MATCHES_STATUS_TEXT)).toBeNull());
    expect(document.querySelector('.sv-status-slot')).toBe(slot);
  });

  it('applies a re-rank at once when the user is not on the rows', async () => {
    await searchUntilPreviewShown();
    expect(rowTitles()).toEqual(['Alpha trial', 'Beta trial']);

    resolveFullSearch(REVERSED);
    await waitFor(() => expect(rowTitles()).toEqual(['Beta trial', 'Alpha trial']));
    expect(screen.queryByRole('button', { name: UPDATED_RESULTS_PILL_LABEL })).toBeNull();
  });

  it('holds a re-rank behind "Updated results" while a row is highlighted, and the highlight follows its note', async () => {
    await searchUntilPreviewShown();
    fireEvent.keyDown(screen.getByPlaceholderText(SEARCH_THIS_BOOK_PLACEHOLDER), { key: 'ArrowDown' });
    await waitFor(() => expect(document.activeElement).toBe(rowFor('Alpha trial')));

    resolveFullSearch(REVERSED);
    const pill = await screen.findByRole('button', { name: UPDATED_RESULTS_PILL_LABEL });
    expect(rowTitles()).toEqual(['Alpha trial', 'Beta trial']);

    fireEvent.click(pill);
    await waitFor(() => expect(rowTitles()).toEqual(['Beta trial', 'Alpha trial']));
    expect(screen.queryByRole('button', { name: UPDATED_RESULTS_PILL_LABEL })).toBeNull();
    expect(rowFor('Alpha trial').closest('li')?.className).toContain('sv-hit-row--highlighted');
    expect(rowFor('Beta trial').closest('li')?.className).not.toContain('sv-hit-row--highlighted');
  });

  it('holds a re-rank while a pointer is down in the list', async () => {
    await searchUntilPreviewShown();
    fireEvent.pointerDown(rowFor('Beta trial'));

    resolveFullSearch(REVERSED);
    expect(await screen.findByRole('button', { name: UPDATED_RESULTS_PILL_LABEL })).toBeTruthy();
    expect(rowTitles()).toEqual(['Alpha trial', 'Beta trial']);
  });

  it('Back after opening a hit keeps the held full results behind the pill, not the preview alone', async () => {
    useStore.setState({ view: 'search', book: { path: '/books/open' } as BookInfo });
    const view = render(<SearchView />);
    fireEvent.change(screen.getByPlaceholderText(SEARCH_THIS_BOOK_PLACEHOLDER), { target: { value: 'trial' } });
    await screen.findByText(TEXT_MATCHES_STATUS_TEXT, {}, { timeout: PREVIEW_SHOWN_TIMEOUT_MS });
    fireEvent.keyDown(screen.getByPlaceholderText(SEARCH_THIS_BOOK_PLACEHOLDER), { key: 'ArrowDown' });
    await waitFor(() => expect(document.activeElement).toBe(rowFor('Alpha trial')));
    resolveFullSearch(REVERSED);
    await screen.findByRole('button', { name: UPDATED_RESULTS_PILL_LABEL });
    fireEvent.click(rowFor('Alpha trial'));
    expect(openEditor).toHaveBeenCalledWith('note-a', 'read');
    view.unmount();

    render(<SearchView />);
    // The opened row is highlighted again, so the full results stay held where they were.
    expect(rowTitles()).toEqual(['Alpha trial', 'Beta trial']);
    await waitFor(() => expect(document.activeElement).toBe(rowFor('Alpha trial')));
    fireEvent.click(screen.getByRole('button', { name: UPDATED_RESULTS_PILL_LABEL }));
    await waitFor(() => expect(rowTitles()).toEqual(['Beta trial', 'Alpha trial']));
    expect(rowFor('Alpha trial').closest('li')?.className).toContain('sv-hit-row--highlighted');
  });

  it('Back with no opened hit shows the held full results directly', async () => {
    useStore.setState({ view: 'search', book: { path: '/books/open' } as BookInfo });
    const view = render(<SearchView />);
    fireEvent.change(screen.getByPlaceholderText(SEARCH_THIS_BOOK_PLACEHOLDER), { target: { value: 'trial' } });
    await screen.findByText(TEXT_MATCHES_STATUS_TEXT, {}, { timeout: PREVIEW_SHOWN_TIMEOUT_MS });
    fireEvent.pointerDown(rowFor('Beta trial'));
    resolveFullSearch(REVERSED);
    await screen.findByRole('button', { name: UPDATED_RESULTS_PILL_LABEL });
    // Left for the editor some other way (a related note): no hit was opened from the rows.
    view.unmount();

    render(<SearchView />);
    expect(rowTitles()).toEqual(['Beta trial', 'Alpha trial']);
    expect(screen.queryByRole('button', { name: UPDATED_RESULTS_PILL_LABEL })).toBeNull();
  });

  it('opens nothing from a row whose results answer an older query, by click or Enter', async () => {
    vi.mocked(api.search).mockImplementation(async () => PREVIEW);
    render(<SearchView />);
    const input = screen.getByPlaceholderText(SEARCH_THIS_BOOK_PLACEHOLDER);
    fireEvent.change(input, { target: { value: 'trial' } });
    await screen.findByText('Alpha trial');
    // The search for the new text is still debouncing: the rows answer "trial".
    fireEvent.change(input, { target: { value: 'trials' } });
    fireEvent.click(rowFor('Alpha trial'));
    fireEvent.keyDown(rowFor('Alpha trial'), { key: 'Enter' });
    expect(openEditor).not.toHaveBeenCalled();
  });
});
