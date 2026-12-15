// The reader's place in the book: remembering it, and scrolling to a place exactly.
// A raw scrollTop does not name a place in a windowed document. Blocks that were never drawn
// count at an estimated height, so after a remount the same scrollTop falls in another chapter.
// A heading or note plus an offset past its start does name one (bookReadingPlaces.ts).

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef } from 'react';
import type { BookBlock, BookTocNote } from './bookBlocks';
import {
  anchorInChangedBook, listBookPlaces, placeKeyOfNote, type BookPlace, type BookPlaces, type BookReadingAnchor,
} from './bookReadingPlaces';
import type { BookVirtualizer } from './useBookWindowing';

export const BOOK_LANDING_CONFIG = {
  /** Scroll differences below this are rounding, not drift. */
  alignmentTolerancePx: 1,
  /** Aligned for this many frames in a row, with the text drawn, counts as landed. */
  settledFrameCount: 4,
  /** Give up correcting after this long (a slow phone renders markdown within it). */
  maxLandingMs: 4000,
  /** The reader is still scrolling (a fling included) this long after a scroll event. */
  readerScrollingMs: 150,
} as const;

function isSamePlace(first: BookReadingAnchor | null, second: BookReadingAnchor | null): boolean {
  if (!first || !second) return first === second;
  return first.placeKey === second.placeKey
    && Math.abs(first.offsetPx - second.offsetPx) <= BOOK_LANDING_CONFIG.alignmentTolerancePx;
}

// Anything the reader does to scroll ends the correction, so it never fights them.
const READER_TAKES_OVER_EVENTS = ['wheel', 'touchstart', 'pointerdown', 'keydown'] as const;

/** How far down its block a place starts. Zero without layout work for all but joined notes. */
function placeTopWithinBlock(scroller: HTMLElement, place: BookPlace): number {
  if (place.noteIdWithinBlock === null) return 0;
  const note = Array.from(scroller.querySelectorAll<HTMLElement>('.bv-note'))
    .find((mounted) => mounted.dataset.noteId === place.noteIdWithinBlock);
  const block = note?.closest('.bv-block');
  return note && block ? note.getBoundingClientRect().top - block.getBoundingClientRect().top : 0;
}

/** Markdown renders after its block mounts, and the blocks grow as it arrives. */
function hasUnrenderedNotes(scroller: HTMLElement): boolean {
  return scroller.querySelector('.bv-rendered-note:empty') !== null;
}

export function useBookReadingPosition({ virtualizer, scroller, blocks, reading, initialAnchor }: {
  virtualizer: BookVirtualizer;
  scroller: HTMLElement | null;
  blocks: BookBlock[];
  /** False while Arrange or the Completion log uses the scroller for its own list. */
  reading: boolean;
  /** Null: the start of the book. */
  initialAnchor: BookReadingAnchor | null;
}) {
  const places = useMemo(() => listBookPlaces(blocks), [blocks]);
  const placesRef = useRef<BookPlaces>(places);
  const anchorRef = useRef<BookReadingAnchor | null>(initialAnchor);
  const stopLandingRef = useRef<(() => void) | null>(null);
  const lastReaderScrollAtRef = useRef(Number.NEGATIVE_INFINITY);

  const recordAnchor = useCallback((scrolledElement: HTMLElement) => {
    const block = virtualizer.getVirtualItemForOffset(scrolledElement.scrollTop);
    if (!block) return;
    const offsetInBlock = scrolledElement.scrollTop - block.start;
    // The last place in the block that starts at or above the top of the viewport.
    let anchor: BookReadingAnchor | null = null;
    for (const place of placesRef.current.inReadingOrder) {
      if (place.blockIndex > block.index) break;
      if (place.blockIndex < block.index) continue;
      const placeTop = placeTopWithinBlock(scrolledElement, place);
      if (anchor && placeTop > offsetInBlock + BOOK_LANDING_CONFIG.alignmentTolerancePx) break;
      anchor = { placeKey: place.placeKey, offsetPx: offsetInBlock - placeTop };
    }
    if (anchor) anchorRef.current = anchor;
  }, [virtualizer]);

  /** Scrolls to the anchor and keeps it aligned while blocks are drawn and measured around it. */
  const landOnAnchor = useCallback(() => {
    stopLandingRef.current?.();
    if (!scroller) return;
    const anchor = anchorRef.current;

    const wantedScrollTop = (): number => {
      const place = anchor && placesRef.current.byKey.get(anchor.placeKey);
      // Asking for the offset also brings the measurements up to date before they are read.
      if (!place || !virtualizer.getOffsetForIndex(place.blockIndex, 'start')) return 0;
      const { start, size } = virtualizer.measurementsCache[place.blockIndex];
      // Until its text arrives the block is short; staying inside it keeps it mounted so it can grow.
      return start + Math.min(placeTopWithinBlock(scroller, place) + anchor.offsetPx, Math.max(size - 1, 0));
    };
    const align = (): boolean => {
      const maxScrollTop = Math.max(scroller.scrollHeight - scroller.clientHeight, 0);
      const reachableScrollTop = Math.min(Math.max(wantedScrollTop(), 0), maxScrollTop);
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

  // Must run before the landing below, which looks the anchor up in the new places.
  useLayoutEffect(() => {
    const placesBefore = placesRef.current;
    placesRef.current = places;
    if (anchorRef.current) anchorRef.current = anchorInChangedBook(anchorRef.current, placesBefore, places);
  }, [places]);

  // Lands when the document appears (Back from a note, Done in Arrange) and again when its blocks
  // change: Back first shows the held book, and the re-read may have added or moved notes above
  // the reader. The anchor follows the reader's own scrolling, so this keeps what they are reading
  // still rather than returning them to where they came in.
  useLayoutEffect(() => {
    if (!scroller || !reading) return undefined;
    const readerIsScrolling = performance.now() - lastReaderScrollAtRef.current < BOOK_LANDING_CONFIG.readerScrollingMs;
    const alreadyAtStart = anchorRef.current === null && scroller.scrollTop === 0;
    if (!readerIsScrolling && !alreadyAtStart) landOnAnchor();
    return () => stopLandingRef.current?.();
  }, [landOnAnchor, places, reading, scroller]);

  useEffect(() => {
    if (!scroller || !reading) return undefined;
    const onScroll = () => {
      // Mid-landing positions are not the reader's; the target already is the anchor.
      if (stopLandingRef.current) return;
      const anchorBefore = anchorRef.current;
      recordAnchor(scroller);
      // The virtualizer also scrolls, to hold the passage still when a block above it resizes.
      if (!isSamePlace(anchorBefore, anchorRef.current)) lastReaderScrollAtRef.current = performance.now();
    };
    scroller.addEventListener('scroll', onScroll, { passive: true });
    return () => scroller.removeEventListener('scroll', onScroll);
  }, [reading, recordAnchor, scroller]);

  const scrollToPlace = useCallback((placeKey: string) => {
    anchorRef.current = { placeKey, offsetPx: 0 };
    landOnAnchor();
  }, [landOnAnchor]);

  const scrollToBlock = useCallback((blockIndex: number) => {
    const place = placesRef.current.inReadingOrder.find((candidate) => candidate.blockIndex === blockIndex);
    if (place) scrollToPlace(place.placeKey);
  }, [scrollToPlace]);

  const scrollToNote = useCallback(({ note }: BookTocNote) => scrollToPlace(placeKeyOfNote(note.id)), [scrollToPlace]);

  /** Read as Book View unmounts. */
  const currentAnchor = useCallback(() => anchorRef.current, []);

  return useMemo(() => ({ scrollToBlock, scrollToNote, currentAnchor }), [currentAnchor, scrollToBlock, scrollToNote]);
}
