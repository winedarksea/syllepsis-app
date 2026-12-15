// Scroll-spy asks the virtualizer which block is at the scroll offset. The virtualizer is faked
// with fixed block heights, so offsets map to blocks without layout.
import { act, renderHook } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { BOOK_SCROLL_SPY_CONFIG, tocEntryForBlockIndex, useBookScrollSpy } from './useBookScrollSpy';
import type { BookTocEntry } from './bookBlocks';
import type { BookVirtualizer } from './useBookWindowing';

const BLOCK_HEIGHT_PX = 100;

// Headings at blocks 0, 5 and 9; notes in between.
const tocEntries: BookTocEntry[] = [
  { headingId: 'one', level: 2, depth: 0, text: 'One', blockIndex: 0, notes: [] },
  { headingId: 'two', level: 3, depth: 1, text: 'Two', blockIndex: 5, notes: [] },
  { headingId: 'three', level: 2, depth: 0, text: 'Three', blockIndex: 9, notes: [] },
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
    const { result } = renderHook(() => useBookScrollSpy(fakeVirtualizer(), scroller, tocEntries));
    expect(result.current).toBe('one');

    await scrollTo(scroller, 7 * BLOCK_HEIGHT_PX);
    expect(result.current).toBe('two');

    await scrollTo(scroller, 9 * BLOCK_HEIGHT_PX - BOOK_SCROLL_SPY_CONFIG.readingLineBelowScrollTopPx);
    expect(result.current).toBe('three');

    await scrollTo(scroller, 4 * BLOCK_HEIGHT_PX);
    expect(result.current).toBe('one');
  });

  it('selects the last chapter when scrolled to the bottom, even if it never reaches the reading line', async () => {
    // Twelve blocks in an 800px viewport: scrollTop clamps at 400, where block 4 (chapter "one") is
    // at the reading line, but the short last chapter starting at block 9 is on screen.
    const scroller = document.createElement('div');
    Object.defineProperty(scroller, 'scrollHeight', { configurable: true, value: 12 * BLOCK_HEIGHT_PX });
    Object.defineProperty(scroller, 'clientHeight', { configurable: true, value: 8 * BLOCK_HEIGHT_PX });
    const { result } = renderHook(() => useBookScrollSpy(fakeVirtualizer(), scroller, tocEntries));

    await scrollTo(scroller, 4 * BLOCK_HEIGHT_PX - BOOK_SCROLL_SPY_CONFIG.scrolledToBottomTolerancePx - 1);
    expect(result.current).toBe('one');

    await scrollTo(scroller, 4 * BLOCK_HEIGHT_PX);
    expect(result.current).toBe('three');
  });

  it('starts tracking when the scroller mounts after the Contents arrived', async () => {
    // BookView: items land while loading is still true, so the first render has no scroller.
    const virtualizer = fakeVirtualizer();
    const { result, rerender } = renderHook(
      ({ scroller }: { scroller: HTMLElement | null }) => useBookScrollSpy(virtualizer, scroller, tocEntries),
      { initialProps: { scroller: null as HTMLElement | null } },
    );
    expect(result.current).toBeNull();

    const scroller = document.createElement('div');
    rerender({ scroller });
    expect(result.current).toBe('one');
    await scrollTo(scroller, 7 * BLOCK_HEIGHT_PX);
    expect(result.current).toBe('two');
  });

  it('returns null when the virtualizer has no blocks to report', () => {
    const emptyVirtualizer = { getVirtualItemForOffset: () => undefined } as unknown as BookVirtualizer;
    const { result } = renderHook(() => useBookScrollSpy(emptyVirtualizer, document.createElement('div'), tocEntries));
    expect(result.current).toBeNull();
  });

  it('removes its scroll listener and cancels a pending frame on unmount', () => {
    const scroller = document.createElement('div');
    const removeListenerSpy = vi.spyOn(scroller, 'removeEventListener');
    const cancelFrameSpy = vi.spyOn(globalThis, 'cancelAnimationFrame');
    const { unmount } = renderHook(() => useBookScrollSpy(fakeVirtualizer(), scroller, tocEntries));

    scroller.dispatchEvent(new Event('scroll'));
    unmount();

    expect(removeListenerSpy).toHaveBeenCalledWith('scroll', expect.any(Function));
    expect(cancelFrameSpy).toHaveBeenCalledTimes(1);
    cancelFrameSpy.mockRestore();
  });

  it('finds no chapter for notes above the first heading', () => {
    expect(tocEntryForBlockIndex([{ ...tocEntries[1] }], 2)).toBeNull();
    expect(tocEntryForBlockIndex(tocEntries, 12)?.headingId).toBe('three');
  });
});
