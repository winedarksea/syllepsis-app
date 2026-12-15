// The reader's place in the book: remembering it, and scrolling to a place exactly.
// A raw scrollTop does not name a place in a windowed document. Blocks that were never drawn
// count at an estimated height, so after a remount the same scrollTop falls in another chapter.
// A block key plus an offset inside that block does name one.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef } from 'react';
import type { BookBlock, BookTocNote } from './bookBlocks';
import type { BookVirtualizer } from './useBookWindowing';

export const BOOK_LANDING_CONFIG = {
  /** Scroll differences below this are rounding, not drift. */
  alignmentTolerancePx: 1,
  /** Aligned for this many frames in a row, with the text drawn, counts as landed. */
  settledFrameCount: 4,
  /** Give up correcting after this long (a slow phone renders markdown within it). */
  maxLandingMs: 4000,
} as const;

/** The block at the top of the viewport and how far into it the reader is. Negative above the
 *  first block, where the page header still shows. */
export interface BookReadingAnchor {
  blockKey: string;
  offsetWithinBlockPx: number;
}

interface LandingTarget {
  blockKey: string;
  /** Pixels below the block's top, or the note in the block to align with. */
  within: { offsetPx: number } | { noteId: string };
}

// Anything the reader does to scroll ends the correction, so it never fights them.
const READER_TAKES_OVER_EVENTS = ['wheel', 'touchstart', 'pointerdown', 'keydown'] as const;

function mountedNoteElement(scroller: HTMLElement, noteId: string): HTMLElement | undefined {
  return Array.from(scroller.querySelectorAll<HTMLElement>('.bv-note')).find((note) => note.dataset.noteId === noteId);
}

/** Markdown renders after its block mounts, and the blocks grow as it arrives. */
function hasUnrenderedNotes(scroller: HTMLElement): boolean {
  return scroller.querySelector('.bv-rendered-note:empty') !== null;
}

function offsetWithinBlock(scroller: HTMLElement, within: LandingTarget['within'], blockHeightPx: number): number {
  if ('noteId' in within) {
    const note = mountedNoteElement(scroller, within.noteId);
    const block = note?.closest('.bv-block');
    return note && block ? note.getBoundingClientRect().top - block.getBoundingClientRect().top : 0;
  }
  // Until its text arrives the block is short; staying inside it keeps it mounted so it can grow.
  return Math.min(within.offsetPx, Math.max(blockHeightPx - 1, 0));
}

export function useBookReadingPosition({ virtualizer, scroller, blocks, reading, initialAnchor }: {
  virtualizer: BookVirtualizer;
  scroller: HTMLElement | null;
  blocks: BookBlock[];
  /** False while Arrange or the Completion log uses the scroller for its own list. */
  reading: boolean;
  initialAnchor: BookReadingAnchor | null;
}) {
  const anchorRef = useRef<BookReadingAnchor | null>(initialAnchor);
  const stopLandingRef = useRef<(() => void) | null>(null);
  const blocksRef = useRef(blocks);
  useLayoutEffect(() => { blocksRef.current = blocks; }, [blocks]);

  const recordAnchor = useCallback((scrolledElement: HTMLElement) => {
    const block = virtualizer.getVirtualItemForOffset(scrolledElement.scrollTop);
    if (!block) return;
    anchorRef.current = { blockKey: String(block.key), offsetWithinBlockPx: scrolledElement.scrollTop - block.start };
  }, [virtualizer]);

  /** Scrolls to `target` and keeps it aligned while blocks are drawn and measured around it. */
  const landOn = useCallback((target: LandingTarget) => {
    stopLandingRef.current?.();
    if (!scroller) return;

    const align = (): boolean => {
      const blockIndex = blocksRef.current.findIndex((block) => block.key === target.blockKey);
      // Also brings the measurements up to date before they are read.
      if (blockIndex === -1 || !virtualizer.getOffsetForIndex(blockIndex, 'start')) return true;
      const { start, size } = virtualizer.measurementsCache[blockIndex];
      const wantedScrollTop = start + offsetWithinBlock(scroller, target.within, size);
      const maxScrollTop = Math.max(scroller.scrollHeight - scroller.clientHeight, 0);
      const reachableScrollTop = Math.min(Math.max(wantedScrollTop, 0), maxScrollTop);
      if (Math.abs(scroller.scrollTop - reachableScrollTop) <= BOOK_LANDING_CONFIG.alignmentTolerancePx) return true;
      virtualizer.scrollToOffset(reachableScrollTop);
      return false;
    };

    let pendingFrame: number | null = null;
    let alignedFrameCount = 0;
    const startedAt = performance.now();
    const stop = () => {
      if (pendingFrame !== null) cancelAnimationFrame(pendingFrame);
      for (const eventName of READER_TAKES_OVER_EVENTS) window.removeEventListener(eventName, stopAtShownPlace, true);
      if (stopLandingRef.current === stop) stopLandingRef.current = null;
    };
    const stopAtShownPlace = () => {
      stop();
      recordAnchor(scroller);
    };
    const correctEachFrame = () => {
      pendingFrame = null;
      alignedFrameCount = align() && !hasUnrenderedNotes(scroller) ? alignedFrameCount + 1 : 0;
      const outOfTime = performance.now() - startedAt > BOOK_LANDING_CONFIG.maxLandingMs;
      if (alignedFrameCount < BOOK_LANDING_CONFIG.settledFrameCount && !outOfTime) {
        pendingFrame = requestAnimationFrame(correctEachFrame);
        return;
      }
      stopAtShownPlace();
    };
    for (const eventName of READER_TAKES_OVER_EVENTS) {
      window.addEventListener(eventName, stopAtShownPlace, { capture: true, passive: true });
    }
    stopLandingRef.current = stop;
    align();
    pendingFrame = requestAnimationFrame(correctEachFrame);
  }, [recordAnchor, scroller, virtualizer]);

  // Back from a note, and Done in Arrange, return to where the reader was.
  useLayoutEffect(() => {
    if (!scroller || !reading) return undefined;
    const anchor = anchorRef.current;
    if (anchor) landOn({ blockKey: anchor.blockKey, within: { offsetPx: anchor.offsetWithinBlockPx } });
    return () => stopLandingRef.current?.();
  }, [landOn, reading, scroller]);

  useEffect(() => {
    if (!scroller || !reading) return undefined;
    // Mid-landing positions are not the reader's; the target already is the anchor.
    const onScroll = () => { if (!stopLandingRef.current) recordAnchor(scroller); };
    scroller.addEventListener('scroll', onScroll, { passive: true });
    return () => scroller.removeEventListener('scroll', onScroll);
  }, [reading, recordAnchor, scroller]);

  const scrollToBlock = useCallback((blockIndex: number) => {
    const block = blocksRef.current[blockIndex];
    if (!block) return;
    anchorRef.current = { blockKey: block.key, offsetWithinBlockPx: 0 };
    landOn({ blockKey: block.key, within: { offsetPx: 0 } });
  }, [landOn]);

  const scrollToNote = useCallback(({ note, blockIndex }: BookTocNote) => {
    const block = blocksRef.current[blockIndex];
    if (!block) return;
    anchorRef.current = { blockKey: block.key, offsetWithinBlockPx: 0 };
    landOn({ blockKey: block.key, within: { noteId: note.id } });
  }, [landOn]);

  /** Read as Book View unmounts. */
  const currentAnchor = useCallback(() => anchorRef.current, []);

  return useMemo(() => ({ scrollToBlock, scrollToNote, currentAnchor }), [currentAnchor, scrollToBlock, scrollToNote]);
}
