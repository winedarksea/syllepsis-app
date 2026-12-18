// "Open here" on a search passage: the editor gets the passage to land on, and Back (the held
// session the reading trail returns to) focuses that same passage, found again by identity
// after a revalidation re-ranks or drops passages.

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { dropHeldListView } from '../lib/heldListViewStore';
import { DEFERRED_REVALIDATION_DELAY_MS } from '../lib/bookChangeMarks';
import { recordInvokedCommand } from '../lib/ipcWriteRevision';
import { searchHit } from '../test/searchHitFixture';
import type { BookInfo, SearchHitPassage } from '../types';
import { SearchView } from './SearchView';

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
const QUERY = 'mounting angle';
const PASSAGES: SearchHitPassage[] = [
  { heading: 'Trial 14', heading_slug: 'trial-14', excerpt: 'Its mounting angle slipped.', quote: 'Its mounting angle slipped.', match_kind: 'literal' },
  {
    heading: 'Trial 17', heading_slug: 'trial-17', excerpt: 'Checked the mounting angle again.',
    quote: 'Checked the mounting angle again.', match_kind: 'literal',
    passage_range: { byte_start: 55, byte_end: 88 }, passage_fingerprint: 0x5eed,
  },
];
const HITS = [searchHit('pilot', 'Pilot notes'), searchHit('journal', 'Journal', { passages: PASSAGES })];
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

describe('SearchView passages', () => {
  it('opens the second passage in Read with its landing and body range, and Back focuses that passage', async () => {
    const view = render(<SearchView />);
    fireEvent.change(screen.getByPlaceholderText(SEARCH_PLACEHOLDER), { target: { value: QUERY } });
    fireEvent.click(await screen.findByRole('button', { name: 'Open here: Trial 17' }));
    expect(openEditor).toHaveBeenCalledWith('journal', 'read', {
      passageLanding: {
        quote: PASSAGES[1].quote, heading: 'Trial 17', excerpt: PASSAGES[1].excerpt, findPattern: QUERY,
        passageLocation: { range: { byte_start: 55, byte_end: 88 }, fingerprint: 0x5eed },
      },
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

  it('Back focuses the opened passage by identity after a revalidation re-ranks the passages', async () => {
    await searchThenOpenPassage('Open here: Trial 17');
    recordInvokedCommand('update_note');
    const reranked = [PASSAGES[1], PASSAGES[0]];
    vi.mocked(api.search).mockImplementation(async () => ({
      hits: [HITS[0], searchHit('journal', 'Journal', { passages: reranked })], facets: [],
    }));

    render(<SearchView />);
    await waitPastDeferredRevalidation();
    await waitFor(() => expect(document.activeElement?.getAttribute('data-search-passage-index')).toBe('0'));
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Open here: Trial 17' }));
  });

  it('Back focuses the row title when the opened passage is gone after a revalidation', async () => {
    await searchThenOpenPassage('Open here: Trial 17');
    recordInvokedCommand('update_note');
    const replacement: SearchHitPassage = { ...PASSAGES[1], heading: 'Trial 18', quote: 'A new mounting angle.' };
    vi.mocked(api.search).mockImplementation(async () => ({
      hits: [HITS[0], searchHit('journal', 'Journal', { passages: [PASSAGES[0], replacement] })], facets: [],
    }));

    render(<SearchView />);
    await screen.findByRole('button', { name: 'Open here: Trial 18' }, { timeout: REVALIDATION_SETTLE_MS + 1000 });
    await waitPastDeferredRevalidation();
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Journal' }));
  });

  it('opens nothing from a passage whose results answer an older query', async () => {
    render(<SearchView />);
    const input = screen.getByPlaceholderText(SEARCH_PLACEHOLDER);
    fireEvent.change(input, { target: { value: QUERY } });
    const passageButton = await screen.findByRole('button', { name: 'Open here: Trial 17' });
    // Typed on, but the debounced search for the new text has not answered yet.
    fireEvent.change(input, { target: { value: `${QUERY} again` } });
    fireEvent.click(passageButton);
    fireEvent.keyDown(passageButton, { key: 'Enter' });
    expect(openEditor).not.toHaveBeenCalled();
  });
});

/** Search, open a passage with "Open here", and leave for the editor. */
async function searchThenOpenPassage(passageButtonName: string) {
  const view = render(<SearchView />);
  fireEvent.change(screen.getByPlaceholderText(SEARCH_PLACEHOLDER), { target: { value: QUERY } });
  fireEvent.click(await screen.findByRole('button', { name: passageButtonName }));
  view.unmount();
}

async function waitPastDeferredRevalidation() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, REVALIDATION_SETTLE_MS));
  });
}
