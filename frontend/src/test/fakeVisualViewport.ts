import { act } from '@testing-library/react';

/**
 * Installs a window.visualViewport (jsdom has none) of the given layout height. `showKeyboard`
 * shrinks the visible area the way Android's soft keyboard does and fires resize; the returned
 * `restore` removes the fake. Call `restore` in afterEach.
 */
export function fakeVisualViewport(layoutHeightPx: number) {
  const originalInnerHeight = window.innerHeight;
  const viewport = Object.assign(new EventTarget(), { height: layoutHeightPx, offsetTop: 0, scale: 1 });
  Object.defineProperty(window, 'innerHeight', { configurable: true, value: layoutHeightPx });
  Object.defineProperty(window, 'visualViewport', { configurable: true, value: viewport });

  const resizeVisibleArea = (visibleHeightPx: number, offsetTopPx = 0) => {
    viewport.height = visibleHeightPx;
    viewport.offsetTop = offsetTopPx;
    act(() => { viewport.dispatchEvent(new Event('resize')); });
  };
  return {
    showKeyboard: (keyboardHeightPx: number) => resizeVisibleArea(layoutHeightPx - keyboardHeightPx),
    hideKeyboard: () => resizeVisibleArea(layoutHeightPx),
    restore: () => {
      Object.defineProperty(window, 'innerHeight', { configurable: true, value: originalInnerHeight });
      Object.defineProperty(window, 'visualViewport', { configurable: true, value: undefined });
    },
  };
}
