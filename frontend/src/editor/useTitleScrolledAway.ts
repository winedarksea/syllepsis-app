// Phones in Edit: the editable title is the only one on screen. Once it has scrolled off (or Focus
// hides it), the header takes over saying which note this is.

import { useEffect, useState, type RefObject } from 'react';

const TITLE_FIELD_SELECTOR = '.editor-content .editor-title';
const NOTE_SCROLLER_SELECTOR = '.editor-content';

/** `enabled`: the title field is in the heading over the body, not in the header itself. */
export function useTitleScrolledAway(editorContainerRef: RefObject<HTMLElement | null>, enabled: boolean): boolean {
  const [scrolledAway, setScrolledAway] = useState(false);
  useEffect(() => {
    const container = editorContainerRef.current;
    const titleField = container?.querySelector(TITLE_FIELD_SELECTOR);
    if (!enabled || !container || !titleField || typeof IntersectionObserver === 'undefined') return undefined;
    const observer = new IntersectionObserver(
      (entries) => setScrolledAway(!entries[entries.length - 1].isIntersecting),
      { root: container.querySelector(NOTE_SCROLLER_SELECTOR) },
    );
    observer.observe(titleField);
    return () => {
      observer.disconnect();
      setScrolledAway(false);
    };
  }, [editorContainerRef, enabled]);
  return enabled && scrolledAway;
}
