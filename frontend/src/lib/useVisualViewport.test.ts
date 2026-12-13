import { renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { fakeVisualViewport } from '../test/fakeVisualViewport';
import {
  VISUAL_VIEWPORT_CONFIG, measureVisualViewport, subscribeToVisualViewport, useVisualViewport,
} from './useVisualViewport';

const A03S_LAYOUT_HEIGHT = 601;
const A03S_KEYBOARD_HEIGHT = 280;
const VISUAL_VIEWPORT_HEIGHT_CSS_VARIABLE = '--visual-viewport-height';

let restoreViewport: (() => void) | null = null;
afterEach(() => {
  restoreViewport?.();
  restoreViewport = null;
});

describe('measureVisualViewport', () => {
  it('reports the layout height and no keyboard while nothing shrinks the view', () => {
    expect(measureVisualViewport({ height: 601, offsetTop: 0, scale: 1 }, 601))
      .toEqual({ height: 601, offsetTop: 0, layoutHeight: 601, shrunk: false, keyboardOpen: false });
    expect(measureVisualViewport(null, 601).keyboardOpen).toBe(false);
  });

  it('flags the keyboard only for a shrink past the threshold', () => {
    const justUnder = 601 - VISUAL_VIEWPORT_CONFIG.keyboardOpenThresholdPixels + 1;
    expect(measureVisualViewport({ height: justUnder, offsetTop: 0, scale: 1 }, 601))
      .toMatchObject({ shrunk: true, keyboardOpen: false });
    expect(measureVisualViewport({ height: 321, offsetTop: 40, scale: 1 }, 601))
      .toEqual({ height: 321, offsetTop: 40, layoutHeight: 601, shrunk: true, keyboardOpen: true });
  });

  it('ignores a pinch-zoomed visual viewport', () => {
    expect(measureVisualViewport({ height: 300, offsetTop: 100, scale: 2 }, 601).keyboardOpen).toBe(false);
  });
});

describe('useVisualViewport', () => {
  it('re-renders with keyboardOpen as the soft keyboard opens and closes', () => {
    const fake = fakeVisualViewport(A03S_LAYOUT_HEIGHT);
    restoreViewport = fake.restore;
    const { result, unmount } = renderHook(() => useVisualViewport());
    expect(result.current.keyboardOpen).toBe(false);

    fake.showKeyboard(A03S_KEYBOARD_HEIGHT);
    expect(result.current).toMatchObject({ keyboardOpen: true, height: A03S_LAYOUT_HEIGHT - A03S_KEYBOARD_HEIGHT });
    expect(document.documentElement.style.getPropertyValue(VISUAL_VIEWPORT_HEIGHT_CSS_VARIABLE))
      .toBe(`${A03S_LAYOUT_HEIGHT - A03S_KEYBOARD_HEIGHT}px`);

    fake.hideKeyboard();
    expect(result.current.keyboardOpen).toBe(false);
    unmount();
  });

  it('clears the CSS variables once the last subscriber leaves', () => {
    restoreViewport = fakeVisualViewport(A03S_LAYOUT_HEIGHT).restore;
    const rootStyle = document.documentElement.style;
    const unsubscribeFirst = subscribeToVisualViewport(() => {});
    const unsubscribeSecond = subscribeToVisualViewport(() => {});
    expect(rootStyle.getPropertyValue(VISUAL_VIEWPORT_HEIGHT_CSS_VARIABLE)).toBe(`${A03S_LAYOUT_HEIGHT}px`);
    unsubscribeFirst();
    expect(rootStyle.getPropertyValue(VISUAL_VIEWPORT_HEIGHT_CSS_VARIABLE)).toBe(`${A03S_LAYOUT_HEIGHT}px`);
    unsubscribeSecond();
    expect(rootStyle.getPropertyValue(VISUAL_VIEWPORT_HEIGHT_CSS_VARIABLE)).toBe('');
  });
});
