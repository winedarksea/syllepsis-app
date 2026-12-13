import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { dropHeldListView } from '../../lib/heldListViewStore';
import { searchHit } from '../../test/searchHitFixture';
import { SearchView } from '../SearchView';
import { SEARCH_FILTERS_DIALOG_TITLE } from './SearchFiltersDialog';
import { buildBackendSearchFilter, DEFAULT_SEARCH_FILTERS } from './searchFilters';

vi.mock('../../lib/api', () => ({
  api: {
    search: vi.fn(),
    prepareSearch: vi.fn(async () => undefined),
    getBookConfig: vi.fn(async () => ({ search: { max_passages_per_hit: 2 } })),
    searchAcrossBooks: vi.fn(),
    relatedNotes: vi.fn(async () => []),
  },
}));

const SEARCH_PLACEHOLDER = 'Search this book';

function filtersButton() {
  return screen.getByRole('button', { name: /^Filters/ });
}

function filtersDialog() {
  return screen.getByRole('dialog', { name: SEARCH_FILTERS_DIALOG_TITLE });
}

async function searchForGravity() {
  render(<SearchView />);
  fireEvent.change(screen.getByPlaceholderText(SEARCH_PLACEHOLDER), { target: { value: 'gravity' } });
  await screen.findByText('Gravity notes');
}

beforeEach(() => {
  dropHeldListView();
  vi.mocked(api.search).mockReset();
  vi.mocked(api.search).mockImplementation(async () => ({ hits: [searchHit('n1', 'Gravity notes')], facets: [] }));
});

afterEach(cleanup);

describe('Search Filters dialog', () => {
  it('opens from a Filters button that announces a dialog, and closes on Done', async () => {
    await searchForGravity();
    const button = filtersButton();
    expect(button.getAttribute('aria-haspopup')).toBe('dialog');
    expect(button.getAttribute('aria-expanded')).toBe('false');

    fireEvent.click(button);
    expect(filtersDialog()).toBeTruthy();
    expect(button.getAttribute('aria-expanded')).toBe('true');
    expect(button.getAttribute('aria-controls')).toBe(filtersDialog().id);

    fireEvent.click(within(filtersDialog()).getByRole('button', { name: 'Done' }));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('offers the Sources / My notes filter and counts it on the button and as a chip', async () => {
    await searchForGravity();
    fireEvent.click(filtersButton());
    fireEvent.change(within(filtersDialog()).getByLabelText('Show'), { target: { value: 'own_notes' } });
    fireEvent.click(within(filtersDialog()).getByRole('button', { name: 'Done' }));

    expect(filtersButton().textContent).toBe('tuneFilters (1)');
    expect(screen.getByRole('button', { name: /^Remove filter: / })).toBeTruthy();
    await waitFor(() => expect(api.search).toHaveBeenLastCalledWith('gravity', expect.objectContaining({ provenance: 'own_notes' })));
  });

  it('sends core exactly the filter the panel used to send', async () => {
    await searchForGravity();
    fireEvent.click(filtersButton());
    const dialog = filtersDialog();
    fireEvent.click(within(dialog).getByLabelText('Starred only'));
    fireEvent.change(within(dialog).getByLabelText('Length'), { target: { value: '1' } });

    const expectedState = { ...DEFAULT_SEARCH_FILTERS, starredOnly: true, lengthIndex: 1 };
    await waitFor(() => expect(api.search).toHaveBeenLastCalledWith('gravity', buildBackendSearchFilter(expectedState)));
  });

  it('clears every filter from the dialog and hides Clear once nothing is set', async () => {
    await searchForGravity();
    fireEvent.click(filtersButton());
    expect(within(filtersDialog()).queryByRole('button', { name: 'Clear all filters' })).toBeNull();
    fireEvent.click(within(filtersDialog()).getByLabelText('Starred only'));

    fireEvent.click(within(filtersDialog()).getByRole('button', { name: 'Clear all filters' }));
    expect((within(filtersDialog()).getByLabelText('Starred only') as HTMLInputElement).checked).toBe(false);
    expect(within(filtersDialog()).queryByRole('button', { name: 'Clear all filters' })).toBeNull();
    await waitFor(() => expect(api.search).toHaveBeenLastCalledWith('gravity', buildBackendSearchFilter(DEFAULT_SEARCH_FILTERS)));
  });
});
