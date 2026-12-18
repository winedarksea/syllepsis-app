// "Search in this category" (CategoryView) opens Search filtered to that category with an empty
// query: it wins over a held session, shows the filter as a removable chip, says where typing
// will search, and is taken once so a later visit starts as before.

import { StrictMode } from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { dropHeldListView, holdListView } from '../lib/heldListViewStore';
import { currentBookChangeMarks } from '../lib/bookChangeMarks';
import { searchHit } from '../test/searchHitFixture';
import type { BookInfo, CategoryListing } from '../types';
import { SEARCH_RESULTS_WINDOW_SIZE, SearchView } from './SearchView';
import { DEFAULT_SEARCH_FILTERS, searchRequestKey, type SearchFilterState } from './search/searchFilters';
import type { HeldSearchSession } from './search/useHeldSearchSession';

vi.mock('../lib/api', () => ({
  api: {
    search: vi.fn(),
    prepareSearch: vi.fn(async () => undefined),
    getBookConfig: vi.fn(async () => ({ search: { max_passages_per_hit: 2 } })),
    searchAcrossBooks: vi.fn(),
    relatedNotes: vi.fn(async () => []),
  },
}));

const BOOK_PATH = '/books/open';
const SEARCH_PLACEHOLDER = 'Search this book';
const WORK_CATEGORY: CategoryListing = { name: 'work', long_name: 'Work', heading_level: 2, hidden_in_lists: false };
const TYPE_TO_SEARCH_IN_WORK = 'Type to search in Work.';

/** A session held from an earlier visit: a query and a filter the category search must not keep. */
function holdEarlierSearchSession() {
  const filters: SearchFilterState = { ...DEFAULT_SEARCH_FILTERS, starredOnly: true };
  const session: HeldSearchSession = {
    query: 'insulation',
    filters,
    shown: {
      results: { hits: [searchHit('note-a', 'Alpha insulation')], facets: [] },
      crossBookResults: null,
      resultsRequestKey: searchRequestKey('insulation', filters),
    },
    heldUpdatedResults: null,
    visibleCount: SEARCH_RESULTS_WINDOW_SIZE,
    openedHit: null,
  };
  holdListView('search', 'search', BOOK_PATH, session, 0, currentBookChangeMarks());
}

/** Each chip's accessible name ("Remove filter: …"). */
function activeFilterChipNames(): string[] {
  const chips = screen.queryByRole('list', { name: 'Active filters' });
  return chips ? [...chips.querySelectorAll('button')].map((chip) => chip.getAttribute('aria-label') ?? '') : [];
}

beforeEach(() => {
  dropHeldListView();
  useStore.setState({
    view: 'category',
    book: { path: BOOK_PATH } as BookInfo,
    categories: [WORK_CATEGORY],
    searchCategoryFilterRequest: null,
    openEditor: vi.fn(),
  });
  vi.mocked(api.search).mockReset();
  vi.mocked(api.search).mockImplementation(async () => ({ hits: [], facets: [] }));
});

afterEach(() => {
  cleanup();
});

describe('SearchView opened filtered to a category', () => {
  it('starts from an empty query and only the category filter, over a held session', async () => {
    holdEarlierSearchSession();
    useStore.getState().openSearchFilteredToCategories(['work']);
    expect(useStore.getState().view).toBe('search');

    render(<SearchView />);

    const queryInput = screen.getByPlaceholderText(SEARCH_PLACEHOLDER) as HTMLInputElement;
    expect(queryInput.value).toBe('');
    expect(document.activeElement).toBe(queryInput);
    expect(screen.queryByText('Alpha insulation')).toBeNull();
    expect(activeFilterChipNames()).toEqual(['Remove filter: #work']);
    expect(screen.getByText(TYPE_TO_SEARCH_IN_WORK)).toBeTruthy();
    expect(api.search).not.toHaveBeenCalled();

    fireEvent.change(queryInput, { target: { value: 'budget' } });
    await waitFor(() => expect(api.search).toHaveBeenCalledWith(
      'budget', expect.objectContaining({ categories: ['work'], starred_only: false }),
    ));
  });

  it('lets the category chip be removed like any filter', () => {
    useStore.getState().openSearchFilteredToCategories(['work']);
    render(<SearchView />);

    fireEvent.click(screen.getByRole('button', { name: 'Remove filter: #work' }));

    expect(activeFilterChipNames()).toEqual([]);
    expect(screen.getByText('Type to search across every note.')).toBeTruthy();
  });

  it('takes the request once, under StrictMode too: Back to Search restores the session as left', async () => {
    useStore.getState().openSearchFilteredToCategories(['work']);
    const firstVisit = render(<StrictMode><SearchView /></StrictMode>);
    expect(activeFilterChipNames()).toEqual(['Remove filter: #work']);
    await waitFor(() => expect(useStore.getState().searchCategoryFilterRequest).toBeNull());
    // The writer clears the filter, then leaves: the session is held without it.
    fireEvent.click(screen.getByRole('button', { name: 'Remove filter: #work' }));
    firstVisit.unmount();

    render(<SearchView />);

    expect(activeFilterChipNames()).toEqual([]);
    expect(screen.queryByText(TYPE_TO_SEARCH_IN_WORK)).toBeNull();
  });

  it('applies a request raised while Search is showing, so none lingers for a later visit', async () => {
    render(<SearchView />);
    const queryInput = screen.getByPlaceholderText(SEARCH_PLACEHOLDER) as HTMLInputElement;
    fireEvent.change(queryInput, { target: { value: 'budget' } });

    act(() => useStore.getState().openSearchFilteredToCategories(['work']));

    expect(queryInput.value).toBe('');
    expect(activeFilterChipNames()).toEqual(['Remove filter: #work']);
    expect(useStore.getState().searchCategoryFilterRequest).toBeNull();
  });
});
