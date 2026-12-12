import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { PAGE_HEADER_OVERFLOW_BREAKPOINT_PX } from '../components/PageHeader';
import { fakeViewportWidth } from '../test/fakeViewportWidth';
import { searchHit } from '../test/searchHitFixture';
import { SearchHitRow } from './SearchHitRow';

const originalMatchMedia = window.matchMedia;
const WIDE_VIEWPORT_PX = 1200;

afterEach(() => {
  cleanup();
  window.matchMedia = originalMatchMedia;
});

function renderHitRow(hit = searchHit('n1', 'Gravity notes')) {
  const onOpen = vi.fn();
  render(
    <ul>
      <SearchHitRow hit={hit} selected={false} onSelect={vi.fn()} onOpen={onOpen} />
    </ul>,
  );
  return { onOpen };
}

describe('SearchHitRow', () => {
  it('labels the classification in sentence case', () => {
    renderHitRow(searchHit('n1', 'Gravity notes', { classification: 'factual_claim' }));
    expect(screen.getByText(/Factual claim/)).toBeTruthy();
    expect(screen.queryByText(/Factual Claim/)).toBeNull();
  });

  it('shows a worded Open button on wide screens', () => {
    fakeViewportWidth(WIDE_VIEWPORT_PX);
    renderHitRow();
    const openButton = screen.getByRole('button', { name: 'Open Gravity notes' });
    expect(openButton.textContent).toBe('Open');
    expect(openButton.className).not.toContain('btn--icon');
  });

  it('turns Open into a labelled icon button on phones', () => {
    fakeViewportWidth(PAGE_HEADER_OVERFLOW_BREAKPOINT_PX);
    const { onOpen } = renderHitRow();
    const openButton = screen.getByRole('button', { name: 'Open Gravity notes' });
    expect(openButton.className).toContain('btn--icon');
    expect(openButton.textContent).not.toBe('Open');

    fireEvent.click(openButton);
    expect(onOpen).toHaveBeenCalledWith('n1');
  });
});
