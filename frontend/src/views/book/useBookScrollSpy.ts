// Which chapter the reader is in, for highlighting it in the Contents. Asks the virtualizer which
// block sits at the scroll offset instead of observing every heading: with windowing, most
// headings have no DOM element to observe.

import { useEffect, useState } from 'react';
import type { BookTocEntry } from './bookBlocks';
import type { BookVirtualizer } from './useBookWindowing';

export const BOOK_SCROLL_SPY_CONFIG = {
  /** A heading scrolled to the very top (a Contents pick) can land a fraction of a pixel below
   *  it; looking this far below the top still counts it as the current chapter. */
  readingLineBelowScrollTopPx: 8,
  /** Within this of the bottom the scroller cannot scroll further, so a short last chapter could
   *  never reach the reading line; the last chapter is then the current one. */
  scrolledToBottomTolerancePx: 2,
} as const;

function isScrolledToBottom(scroller: HTMLElement): boolean {
  const distanceFromBottom = scroller.scrollHeight - (scroller.scrollTop + scroller.clientHeight);
  return distanceFromBottom <= BOOK_SCROLL_SPY_CONFIG.scrolledToBottomTolerancePx;
}

/** The last entry whose heading block is at or before `blockIndex`; null before the first heading.
 *  `tocEntries` are in block order. */
export function tocEntryForBlockIndex(tocEntries: BookTocEntry[], blockIndex: number): BookTocEntry | null {
  let low = 0;
  let high = tocEntries.length - 1;
  let found: BookTocEntry | null = null;
  while (low <= high) {
    const middle = (low + high) >> 1;
    if (tocEntries[middle].blockIndex <= blockIndex) {
      found = tocEntries[middle];
      low = middle + 1;
    } else {
      high = middle - 1;
    }
  }
  return found;
}

/** Heading id of the chapter at the scroller's reading line, recomputed at most once a frame.
 *  Takes the scroller element itself, not a ref: the Contents can arrive a render before the
 *  scroller mounts (loading clears separately), and a ref change would never re-run the effect. */
export function useBookScrollSpy(
  virtualizer: BookVirtualizer,
  scroller: HTMLElement | null,
  tocEntries: BookTocEntry[],
): string | null {
  const [currentHeadingId, setCurrentHeadingId] = useState<string | null>(null);

  useEffect(() => {
    if (!scroller || tocEntries.length === 0) return undefined;
    const recompute = () => {
      // A scroller with no overflow is "at the bottom" too, but then the first chapter is current.
      const scrollerOverflows = scroller.scrollHeight > scroller.clientHeight;
      if (scrollerOverflows && isScrolledToBottom(scroller)) {
        setCurrentHeadingId(tocEntries[tocEntries.length - 1].headingId);
        return;
      }
      const readingLineOffset = scroller.scrollTop + BOOK_SCROLL_SPY_CONFIG.readingLineBelowScrollTopPx;
      const blockAtReadingLine = virtualizer.getVirtualItemForOffset(readingLineOffset);
      const entry = blockAtReadingLine ? tocEntryForBlockIndex(tocEntries, blockAtReadingLine.index) : null;
      setCurrentHeadingId(entry?.headingId ?? null);
    };
    let pendingFrame: number | null = null;
    const scheduleRecompute = () => {
      if (pendingFrame !== null) return;
      pendingFrame = requestAnimationFrame(() => {
        pendingFrame = null;
        recompute();
      });
    };
    recompute();
    scroller.addEventListener('scroll', scheduleRecompute, { passive: true });
    return () => {
      scroller.removeEventListener('scroll', scheduleRecompute);
      if (pendingFrame !== null) cancelAnimationFrame(pendingFrame);
    };
  }, [virtualizer, scroller, tocEntries]);

  return currentHeadingId;
}
