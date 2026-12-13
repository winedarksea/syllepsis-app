import { act, cleanup, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { EDITOR_RAIL_CONFIG } from './rail/editorRailConfig';
import { useCompactEditorLayout } from './useCompactEditorLayout';

const PHONE_WIDTH = 390;
const NARROW_DESKTOP_EDITOR_WIDTH = 960;
const WIDE_DESKTOP_EDITOR_WIDTH = 1060;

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
