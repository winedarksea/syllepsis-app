// The computed CSS `color` of an element, kept current as the theme changes. A canvas cannot use
// CSS variables, so the element's stylesheet sets its `color` to a theme token and the browser resolves it.
// Themes switch by changing the App root's data-theme and its inline token map (App.tsx), so a
// MutationObserver on that root sees light/dark, system-scheme and theme-family changes alike.

import { useLayoutEffect, useState, type RefObject } from 'react';

const THEME_ATTRIBUTES = ['data-theme', 'style', 'class'];

export function useThemeResolvedColor(elementRef: RefObject<Element | null>): string | null {
  const [color, setColor] = useState<string | null>(null);
  // Before paint, so the first frame is drawn in the right colour rather than redrawn into it.
  useLayoutEffect(() => {
    const element = elementRef.current;
    if (!element) return;
    // An unchanged string is the same state, so an unrelated root mutation renders nothing.
    const read = () => setColor(getComputedStyle(element).color || null);
    read();
    const themeRoot = element.closest('[data-theme]') ?? document.documentElement;
    const observer = new MutationObserver(read);
    observer.observe(themeRoot, { attributes: true, attributeFilter: THEME_ATTRIBUTES });
    return () => observer.disconnect();
  }, [elementRef]);
  return color;
}
