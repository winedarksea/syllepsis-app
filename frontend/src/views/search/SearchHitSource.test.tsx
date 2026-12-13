// Sources in Search: a hit from an imported source carries its badge outside the open button, the
// badge lists that source in the Notebox, and the "Sources / My notes" filter reaches core.

import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { useStore } from '../../lib/store';
import { searchHit } from '../../test/searchHitFixture';
import type { SourceOrigin } from '../../types';
import { SearchHitRow } from '../SearchHitRow';
import { SearchFilterChips } from './SearchFilterChips';
import { buildBackendSearchFilter, DEFAULT_SEARCH_FILTERS, activeSearchFilterCount } from './searchFilters';

const CHEN: SourceOrigin = { source_id: '01jf3k6w0000000000000000cd', title: 'Chen et al.', kind: 'pdf', page_start: 12 };

afterEach(() => {
  cleanup();
});

function renderRow(source: SourceOrigin | null, tabbable = true) {
  render(
    <ul>
      <SearchHitRow
        hit={searchHit('n1', 'Mounting angle', { source })} index={0} highlighted={false} tabbable={tabbable} query="angle" passageCap={null}
        onOpen={vi.fn()} onOpenPassage={vi.fn()} onKeyDown={vi.fn()} onFocus={vi.fn()}
      />
    </ul>,
  );
}

describe('search hit source badge', () => {
  it('shows the source beside the open button and opens the Notebox on that source', () => {
    useStore.setState({ view: 'search' });
    renderRow(CHEN);
    const badge = screen.getByRole('button', { name: /^Source: Chen et al\. · PDF · p\. 12/ });
    expect(badge.closest('.list-row__body')).toBeNull();
    fireEvent.click(badge);
    expect(useStore.getState().view).toBe('unsorted');
  });

  it('follows the roving focus and is absent for own notes', () => {
    renderRow(CHEN, false);
    expect(screen.getByRole('button', { name: /^Source:/ }).tabIndex).toBe(-1);
    cleanup();
    renderRow(null);
    expect(screen.queryByRole('button', { name: /^Source:/ })).toBeNull();
  });
});

describe('search provenance filter', () => {
  it('sends the provenance to core and counts it as a removable filter', () => {
    const sourcesOnly = { ...DEFAULT_SEARCH_FILTERS, provenance: 'sources' as const };
    expect(buildBackendSearchFilter(DEFAULT_SEARCH_FILTERS).provenance).toBe('any');
    expect(buildBackendSearchFilter(sourcesOnly).provenance).toBe('sources');
    expect(activeSearchFilterCount(sourcesOnly)).toBe(1);

    const onChange = vi.fn();
    render(<SearchFilterChips filters={{ ...sourcesOnly, provenance: 'own_notes' }} onChange={onChange} />);
    fireEvent.click(screen.getByRole('button', { name: 'Remove filter: My notes' }));
    expect(onChange).toHaveBeenCalledWith(expect.objectContaining({ provenance: 'any' }));
  });
});
