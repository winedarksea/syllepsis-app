// Tells a click that means "open this note" from a click that is part of selecting text. The
// browser sends the same `click` for both, so Book View used to open the note as soon as a
// selection drag was released, and the selection was lost.

import { useCallback, useEffect, useMemo, useRef, type MouseEvent, type PointerEvent, type RefObject } from 'react';

export const PROSE_CLICK_CONFIG = {
  /** A mouse click waits this long for the second press of a double-click (which selects a word)
   *  before it opens. Shorter than the OS maximum (500 ms), which would make opening feel stuck. */
  secondPressWaitMs: 350,
} as const;

export interface ProseClickGate {
  /** Attach to the element holding all the prose, so a press anywhere in it is seen. */
  onPointerDownCapture: (event: PointerEvent) => void;
  /** Runs `open` for a plain click; does nothing for one that made, extended or dismissed a selection. */
  openOnPlainClick: (event: MouseEvent, open: () => void) => void;
}

function hasTextSelectionWithin(container: HTMLElement | null): boolean {
  const selection = window.getSelection();
  if (!container || !selection || selection.isCollapsed || selection.rangeCount === 0) return false;
  return selection.getRangeAt(0).intersectsNode(container) && selection.toString() !== '';
}

export function useProseClickGate(proseRef: RefObject<HTMLElement | null>): ProseClickGate {
  // The browser clears a selection during the press, so by `click` it is too late to see that the
  // click only dismissed one.
  const pressStartedWithSelectionRef = useRef(false);
  const pressWasTouchRef = useRef(false);
  const pendingOpenTimerRef = useRef<number | null>(null);

  const cancelPendingOpen = useCallback(() => {
    if (pendingOpenTimerRef.current !== null) window.clearTimeout(pendingOpenTimerRef.current);
    pendingOpenTimerRef.current = null;
  }, []);
  // Whatever the reader does next wins over a click still waiting: the second press of a
  // double-click, a Contents entry, a key, or leaving Book View.
  useEffect(() => {
    const listenerOptions = { capture: true } as const;
    window.addEventListener('pointerdown', cancelPendingOpen, listenerOptions);
    window.addEventListener('keydown', cancelPendingOpen, listenerOptions);
    return () => {
      window.removeEventListener('pointerdown', cancelPendingOpen, listenerOptions);
      window.removeEventListener('keydown', cancelPendingOpen, listenerOptions);
      cancelPendingOpen();
    };
  }, [cancelPendingOpen]);

  const onPointerDownCapture = useCallback((event: PointerEvent) => {
    pressStartedWithSelectionRef.current = hasTextSelectionWithin(proseRef.current);
    pressWasTouchRef.current = event.pointerType === 'touch';
  }, [proseRef]);

  const openOnPlainClick = useCallback((event: MouseEvent, open: () => void) => {
    cancelPendingOpen();
    // detail 0: a click from assistive technology, with no pointer press before it.
    if (event.detail === 0) {
      open();
      return;
    }
    if (pressStartedWithSelectionRef.current || hasTextSelectionWithin(proseRef.current)) return;
    // Touch selects with a long press, never a double tap, so there is nothing to wait for.
    if (pressWasTouchRef.current) {
      open();
      return;
    }
    pendingOpenTimerRef.current = window.setTimeout(() => {
      pendingOpenTimerRef.current = null;
      if (!hasTextSelectionWithin(proseRef.current)) open();
    }, PROSE_CLICK_CONFIG.secondPressWaitMs);
  }, [cancelPendingOpen, proseRef]);

  return useMemo(() => ({ onPointerDownCapture, openOnPlainClick }), [onPointerDownCapture, openOnPlainClick]);
}
