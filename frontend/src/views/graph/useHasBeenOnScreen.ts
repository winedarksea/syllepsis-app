import { useEffect, useState, type RefObject } from 'react';

/** True once the element has been scrolled into view, and from then on: for what a long list should
 * only read for the rows someone looks at. */
export function useHasBeenOnScreen(elementRef: RefObject<Element | null>): boolean {
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    const element = elementRef.current;
    if (seen || !element) return undefined;
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) setSeen(true);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [elementRef, seen]);
  return seen;
}
