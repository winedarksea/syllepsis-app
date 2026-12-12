import { act } from '@testing-library/react';
import { vi } from 'vitest';

/**
 * Fakes a viewport width for `max-width` media queries by replacing `window.matchMedia`; returns
 * a resize that fires change events. Callers restore the original matchMedia in afterEach.
 */
export function fakeViewportWidth(initialWidthPx: number) {
  let widthPx = initialWidthPx;
  const listeners = new Set<() => void>();
  window.matchMedia = vi.fn((query: string) => {
    const maxWidthPx = Number(/max-width:\s*(\d+)px/.exec(query)?.[1] ?? Infinity);
    return {
      get matches() { return widthPx <= maxWidthPx; },
      media: query,
      addEventListener: (_type: string, listener: () => void) => listeners.add(listener),
      removeEventListener: (_type: string, listener: () => void) => listeners.delete(listener),
    };
  }) as unknown as typeof window.matchMedia;
  return (nextWidthPx: number) => {
    widthPx = nextWidthPx;
    act(() => listeners.forEach((listener) => listener()));
  };
}
