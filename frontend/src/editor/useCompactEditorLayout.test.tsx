import { act, cleanup, render, renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { fakeVisualViewport } from '../test/fakeVisualViewport';
import { EDITOR_RAIL_CONFIG } from './rail/editorRailConfig';
import { useCompactEditorLayout } from './useCompactEditorLayout';

const PHONE_WIDTH = 390;
const NARROW_DESKTOP_EDITOR_WIDTH = 960;
const WIDE_DESKTOP_EDITOR_WIDTH = 1060;

const A03S_LAYOUT_HEIGHT = 601;
const A03S_KEYBOARD_HEIGHT = 280;

let resizeObserverCallback: ResizeObserverCallback | null = null;

class FakeResizeObserver {
  constructor(callback: ResizeObserverCallback) { resizeObserverCallback = callback; }
  observe() {}
  disconnect() {}
}

function Probe({ onLayout }: { onLayout: (layout: { compact: boolean; railFits: boolean }) => void }) {
  const { compact, railFits, observeEditorWidth } = useCompactEditorLayout();
  onLayout({ compact, railFits });
  return <div ref={observeEditorWidth} />;
}

function resizeEditorTo(width: number) {
  act(() => resizeObserverCallback?.([{ contentRect: { width } } as ResizeObserverEntry], {} as ResizeObserver));
}

describe('useCompactEditorLayout', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('docks the rail only from the rail breakpoint up; phones and narrow editors stay as they were', () => {
    vi.stubGlobal('ResizeObserver', FakeResizeObserver);
    let latest = { compact: false, railFits: false };
    render(<Probe onLayout={(layout) => { latest = layout; }} />);

    resizeEditorTo(PHONE_WIDTH);
    expect(latest).toEqual({ compact: true, railFits: false });
    resizeEditorTo(NARROW_DESKTOP_EDITOR_WIDTH);
    expect(latest).toEqual({ compact: false, railFits: false });
    resizeEditorTo(WIDE_DESKTOP_EDITOR_WIDTH);
    expect(latest).toEqual({ compact: false, railFits: true });
    resizeEditorTo(EDITOR_RAIL_CONFIG.minimumEditorWidthForRailPixels - 1);
    expect(latest.railFits).toBe(false);
  });
});

let restoreViewport: (() => void) | null = null;
afterEach(() => {
  restoreViewport?.();
  restoreViewport = null;
});

function editorElementOfWidth(width: number) {
  const element = document.createElement('div');
  element.getBoundingClientRect = () => ({ width, top: 0 } as DOMRect);
  return element;
}

function renderLayoutAtWidth(width: number) {
  const hook = renderHook(() => useCompactEditorLayout());
  let disconnectEditor: (() => void) | undefined;
  act(() => { disconnectEditor = hook.result.current.observeEditorWidth(editorElementOfWidth(width)); });
  return {
    result: hook.result,
    unmount: () => {
      disconnectEditor?.();
      hook.unmount();
    },
  };
}

describe('useCompactEditorLayout compactWhileTyping', () => {
  it('turns on with the keyboard on a phone and off when the keyboard closes', () => {
    const fake = fakeVisualViewport(A03S_LAYOUT_HEIGHT);
    restoreViewport = fake.restore;
    const { result, unmount } = renderLayoutAtWidth(PHONE_WIDTH);
    expect(result.current.compact).toBe(true);
    expect(result.current.compactWhileTyping).toBe(false);

    fake.showKeyboard(A03S_KEYBOARD_HEIGHT);
    expect(result.current.compactWhileTyping).toBe(true);

    fake.hideKeyboard();
    expect(result.current.compactWhileTyping).toBe(false);
    unmount();
  });

  it('stays off on a wide editor even with an on-screen keyboard', () => {
    const fake = fakeVisualViewport(A03S_LAYOUT_HEIGHT);
    restoreViewport = fake.restore;
    const { result, unmount } = renderLayoutAtWidth(WIDE_DESKTOP_EDITOR_WIDTH);
    fake.showKeyboard(A03S_KEYBOARD_HEIGHT);
    expect(result.current.compact).toBe(false);
    expect(result.current.compactWhileTyping).toBe(false);
    unmount();
  });
});
