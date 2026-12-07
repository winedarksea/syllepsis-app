// Book View windowing state: which blocks are near the viewport, and where each one sits.
// Drawing every note at once cost 42k DOM nodes, one markdown IPC round-trip per note and 2 s
// frames on a low-end phone (1.5k notes). Blocks are measured after they render; the
// virtualizer corrects scrollTop when a block above the viewport changes height, so browser
// scroll anchoring is turned off on the scroller (BookView.css).

import { useCallback, useLayoutEffect, useState, type RefObject } from 'react';
import { useVirtualizer, type Virtualizer } from '@tanstack/react-virtual';
import type { BookBlock } from './bookBlocks';

export const BOOK_WINDOWING_CONFIG = {
  /** Starting guesses until a block is measured; they only affect scrollbar accuracy. */
  estimatedHeadingHeightPx: 90,
  estimatedParagraphHeightPx: 140,
  /** Blocks kept mounted beyond each viewport edge, so a fling rarely shows blank space. */
  overscanBlockCount: 6,
} as const;

export type BookVirtualizer = Virtualizer<HTMLElement, HTMLDivElement>;

function measureDocumentOffset(scroller: HTMLElement, documentElement: HTMLElement): number {
  return documentElement.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop;
}

/** The document's top within the scroller's content: the page header and publish notices scroll
 *  with the book, so block offsets are measured from below them. `layoutAboveDocumentKey` must
 *  change when an element above the document is added or removed; size changes are observed. */
function useDocumentOffsetWithinScroller(
  scrollerRef: RefObject<HTMLElement | null>,
  documentRef: RefObject<HTMLElement | null>,
  layoutAboveDocumentKey: string,
): number {
  const [offset, setOffset] = useState(0);
  useLayoutEffect(() => {
    const scroller = scrollerRef.current;
    const documentElement = documentRef.current;
    if (!scroller || !documentElement) return;
    const remeasure = () => setOffset(measureDocumentOffset(scroller, documentElement));
    remeasure();
    const observer = new ResizeObserver(remeasure);
    observer.observe(scroller);
    // The container holding the document grows with it; observing it would remeasure every frame.
    for (const child of Array.from(scroller.children)) {
      if (!child.contains(documentElement)) observer.observe(child);
    }
    return () => observer.disconnect();
  }, [scrollerRef, documentRef, layoutAboveDocumentKey]);
  return offset;
}

export function useBookWindowing(
  blocks: BookBlock[],
  scrollerRef: RefObject<HTMLElement | null>,
  documentRef: RefObject<HTMLElement | null>,
  layoutAboveDocumentKey: string,
): { virtualizer: BookVirtualizer; scrollToBlock: (blockIndex: number) => void } {
  const scrollMargin = useDocumentOffsetWithinScroller(scrollerRef, documentRef, layoutAboveDocumentKey);
  // Stable per `blocks`: the virtualizer rebuilds its offset table whenever these identities change.
  const estimateSize = useCallback(
    (index: number) => blocks[index].kind === 'heading'
      ? BOOK_WINDOWING_CONFIG.estimatedHeadingHeightPx
      : BOOK_WINDOWING_CONFIG.estimatedParagraphHeightPx,
    [blocks],
  );
  const getItemKey = useCallback((index: number) => blocks[index].key, [blocks]);
  const getScrollElement = useCallback(() => scrollerRef.current, [scrollerRef]);

  // The compiler warns because the instance's getters can't be memoised. The instance is stable
  // and re-renders BookView on change, and nothing here memoises its getters.
  // eslint-disable-next-line react-hooks/incompatible-library
  const virtualizer = useVirtualizer<HTMLElement, HTMLDivElement>({
    count: blocks.length,
    getScrollElement,
    estimateSize,
    getItemKey,
    overscan: BOOK_WINDOWING_CONFIG.overscanBlockCount,
    scrollMargin,
  });

  const scrollToBlock = useCallback(
    (blockIndex: number) => virtualizer.scrollToIndex(blockIndex, { align: 'start' }),
    [virtualizer],
  );
  return { virtualizer, scrollToBlock };
}
