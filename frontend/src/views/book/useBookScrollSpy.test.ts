// Scroll-spy asks the virtualizer which block is at the scroll offset. The virtualizer is faked
// with fixed block heights, so offsets map to blocks without layout.
import { act, renderHook } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { BOOK_SCROLL_SPY_CONFIG, tocEntryForBlockIndex, useBookScrollSpy } from './useBookScrollSpy';
import type { BookTocEntry } from './bookBlocks';
import type { BookVirtualizer } from './useBookWindowing';

const BLOCK_HEIGHT_PX = 100;

// Headings at blocks 0, 5 and 9; notes in between.
const tocEntries: BookTocEntry[] = [
  { headingId: 'one', level: 2, depth: 0, text: 'One', blockIndex: 0 },
  { headingId: 'two', level: 3, depth: 1, text: 'Two', blockIndex: 5 },
  { headingId: 'three', level: 2, depth: 0, text: 'Three', blockIndex: 9 },
];

function fakeVirtualizer(): BookVirtualizer {
  return {
    getVirtualItemForOffset: (offset: number) => ({ index: Math.floor(offset / BLOCK_HEIGHT_PX) }),
  } as unknown as BookVirtualizer;
}

async function scrollTo(scroller: HTMLElement, scrollTopPx: number) {
  scroller.scrollTop = scrollTopPx;
  await act(async () => {
    scroller.dispatchEvent(new Event('scroll'));
    await new Promise((resolve) => requestAnimationFrame(() => resolve(undefined)));
  });
}

describe('useBookScrollSpy', () => {
  it('highlights the heading of the block at the scroll offset', async () => {
    const scroller = document.createElement('div');
    const { result } = renderHook(() => useBookScrollSpy(fakeVirtualizer(), { current: scroller }, tocEntries));
    expect(result.current).toBe('one');

    await scrollTo(scroller, 7 * BLOCK_HEIGHT_PX);
    expect(result.current).toBe('two');

    await scrollTo(scroller, 9 * BLOCK_HEIGHT_PX - BOOK_SCROLL_SPY_CONFIG.readingLineBelowScrollTopPx);
    expect(result.current).toBe('three');

    await scrollTo(scroller, 4 * BLOCK_HEIGHT_PX);
    expect(result.current).toBe('one');
  });

  it('finds no chapter for notes above the first heading', () => {
    expect(tocEntryForBlockIndex([{ ...tocEntries[1] }], 2)).toBeNull();
    expect(tocEntryForBlockIndex(tocEntries, 12)?.headingId).toBe('three');
  });
});
