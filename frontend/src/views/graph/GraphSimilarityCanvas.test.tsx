import { act, cleanup, render } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { GRAPH_HEIGHT, GRAPH_WIDTH } from '../graphGeometry';
import { GraphSimilarityCanvas } from './GraphSimilarityCanvas';
import type { SimilarityLineBatch } from './similarityLinePlan';

const SIZE = { width: 384, height: 529 };
const VIEW_BOX = { x: 0, y: 0, width: GRAPH_WIDTH, height: GRAPH_HEIGHT };
const BATCHES: SimilarityLineBatch[] = [{ opacity: 0.2, dashed: false, segments: Float32Array.from([100, 100, 400, 300]) }];

/** Every stroke's colour, recorded from a stand-in 2D context (jsdom has none). */
let strokedColors: string[];

function stubCanvasContext() {
  strokedColors = [];
  const context = {
    canvas: { width: 0, height: 0 },
    strokeStyle: '', globalAlpha: 1, lineWidth: 1, lineCap: 'butt',
    setTransform: () => undefined, clearRect: () => undefined, beginPath: () => undefined,
    moveTo: () => undefined, lineTo: () => undefined, setLineDash: () => undefined,
    stroke() { strokedColors.push(this.strokeStyle); },
  };
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(context as unknown as CanvasRenderingContext2D);
}

beforeEach(stubCanvasContext);
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function renderInTheme(color: string, batches = BATCHES) {
  return render(
    <div data-theme="light" style={{ color }}>
      <GraphSimilarityCanvas batches={batches} viewBox={VIEW_BOX} size={SIZE} />
    </div>,
  );
}

describe('GraphSimilarityCanvas', () => {
  it('draws in the theme’s colour and redraws when the theme changes', async () => {
    const { container } = renderInTheme('rgb(1, 2, 3)');
    expect(strokedColors).toEqual(['rgb(1, 2, 3)']);
    const themeRoot = container.querySelector<HTMLElement>('[data-theme]')!;
    await act(async () => {
      themeRoot.style.color = 'rgb(4, 5, 6)';
      await Promise.resolve();
    });
    expect(strokedColors.at(-1)).toBe('rgb(4, 5, 6)');
  });

  it('sizes its backing store by the capped device pixel ratio', () => {
    vi.spyOn(window, 'devicePixelRatio', 'get').mockReturnValue(3);
    const { container } = renderInTheme('rgb(1, 2, 3)');
    const canvas = container.querySelector('canvas')!;
    expect([canvas.width, canvas.height]).toEqual([SIZE.width * 2, SIZE.height * 2]);
    expect(canvas.getAttribute('aria-hidden')).toBe('true');
  });

  it('resizes its backing store when the pixel ratio changes without a resize', () => {
    const pixelRatio = vi.spyOn(window, 'devicePixelRatio', 'get').mockReturnValue(1);
    const resolutionListeners = new Set<() => void>();
    vi.stubGlobal('matchMedia', () => ({
      addEventListener: (_type: string, listener: () => void) => resolutionListeners.add(listener),
      removeEventListener: (_type: string, listener: () => void) => resolutionListeners.delete(listener),
    }));
    const { container } = renderInTheme('rgb(1, 2, 3)');
    const canvas = container.querySelector('canvas')!;
    expect(canvas.width).toBe(SIZE.width);
    pixelRatio.mockReturnValue(2);
    act(() => resolutionListeners.forEach((listener) => listener()));
    expect(canvas.width).toBe(SIZE.width * 2);
  });

  it('keeps the map usable when no 2D context is available', () => {
    vi.mocked(HTMLCanvasElement.prototype.getContext).mockReturnValue(null);
    expect(() => renderInTheme('rgb(1, 2, 3)')).not.toThrow();
  });

  it('frees the backing store when unmounted', () => {
    const { container, unmount } = renderInTheme('rgb(1, 2, 3)');
    const canvas = container.querySelector('canvas')!;
    unmount();
    expect([canvas.width, canvas.height]).toEqual([0, 0]);
  });
});
