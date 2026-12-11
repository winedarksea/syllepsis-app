// Tracks an element's rendered height. Book View uses it to place the narrow Contents drawer
// below the page header, whose tools wrap onto a second row (or more) on narrow shells, so no
// fixed offset fits every width.

import { useCallback, useState } from 'react';

/** Returns a callback ref for the element to measure and its current border-box height in px
 *  (null until it mounts). Re-measures whenever the element resizes. */
export function useMeasuredElementHeight(): [(element: HTMLElement | null) => (() => void) | undefined, number | null] {
  const [heightPx, setHeightPx] = useState<number | null>(null);
  const attachMeasuredElement = useCallback((element: HTMLElement | null) => {
    if (!element) return undefined;
    const measure = () => setHeightPx(element.getBoundingClientRect().height);
    measure();
    // Environment guard only: jsdom has no ResizeObserver; every supported WebView does.
    if (typeof ResizeObserver === 'undefined') return undefined;
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  return [attachMeasuredElement, heightPx];
}
