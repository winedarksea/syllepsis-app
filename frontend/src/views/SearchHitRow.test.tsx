import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { searchHit } from '../test/searchHitFixture';
import type { SearchHit } from '../types';
import { SearchHitRow } from './SearchHitRow';

afterEach(() => {
  cleanup();
});

function renderHitRow(hit: SearchHit = searchHit('n1', 'Gravity notes')) {
  const onOpen = vi.fn();
  const onKeyDown = vi.fn();
  render(
    <ul>
      <SearchHitRow hit={hit} index={3} highlighted={false} tabbable onOpen={onOpen} onKeyDown={onKeyDown} onFocus={vi.fn()} />
    </ul>,
  );
  return { onOpen, onKeyDown };
}

describe('SearchHitRow', () => {
  it('labels the classification in sentence case', () => {
    renderHitRow(searchHit('n1', 'Gravity notes', { classification: 'factual_claim' }));
    expect(screen.getByText('Factual claim')).toBeTruthy();
    expect(screen.queryByText(/Factual Claim/)).toBeNull();
  });

  it('opens on a single click, reporting its index', () => {
    const { onOpen } = renderHitRow();
    fireEvent.click(screen.getByRole('button', { name: 'Gravity notes' }));
    expect(onOpen).toHaveBeenCalledWith(3);
  });

  it('titles an untitled hit by its first line instead of "(untitled)"', () => {
    renderHitRow(searchHit('n1', '', { first_line: 'Insulation for the north wall', summary: 'A summary' }));
    expect(screen.getByRole('button', { name: 'Insulation for the north wall' })).toBeTruthy();
    expect(screen.queryByText('(untitled)')).toBeNull();
  });

  it('uses the shared row anatomy with no empty meta-line children', () => {
    renderHitRow(searchHit('n1', 'Gravity notes', { archived: true, categories: ['physics'] }));
    const row = screen.getByRole('button', { name: 'Gravity notes' });
    expect(row.querySelector('.list-row__heading .list-row__title')?.textContent).toBe('Gravity notes');
    expect(row.querySelector('.list-row__meta')).toBeNull();
    const metaLine = row.querySelector('.list-row__meta-line')!;
    expect(metaLine.lastElementChild?.matches('time.list-row__date')).toBe(true);
    row.querySelectorAll('.list-row__meta-line > *').forEach((child) => {
      expect(child.textContent?.trim()).not.toBe('');
    });
    expect(screen.getByText('Archived')).toBeTruthy();
    expect(screen.getByText('#physics')).toBeTruthy();
  });

  it('carries its result index for the roving focus', () => {
    renderHitRow();
    expect(screen.getByRole('button', { name: 'Gravity notes' }).getAttribute('data-search-result-index')).toBe('3');
  });
});
