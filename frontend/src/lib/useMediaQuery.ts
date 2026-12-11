import { useCallback, useSyncExternalStore } from 'react';

/** Whether a CSS media query currently matches, updating on change. Read synchronously on first
 *  render so layouts chosen from it never flash the other variant. Without matchMedia (jsdom,
 *  very old WebViews) it reports false, i.e. the wide layout. */
export function useMediaQuery(query: string): boolean {
  const subscribe = useCallback((notify: () => void) => {
    if (typeof window === 'undefined' || !window.matchMedia) return () => {};
    const mediaQueryList = window.matchMedia(query);
    mediaQueryList.addEventListener('change', notify);
    return () => mediaQueryList.removeEventListener('change', notify);
  }, [query]);
  const readMatches = () => typeof window !== 'undefined' && !!window.matchMedia?.(query).matches;
  return useSyncExternalStore(subscribe, readMatches, () => false);
}
