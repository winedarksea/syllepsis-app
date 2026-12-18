import { describe, expect, it } from 'vitest';
import { GRAPH_HEIGHT, GRAPH_WIDTH } from '../graphGeometry';
import { applyMatrix, meetFitScreenMatrix, PHONE_GRAPH_CANVAS_RECT } from './svgMeetFitTestStubs';
import {
  cappedPixelRatio, drawSimilarityLineBatches, meetFitTransform, SIMILARITY_LINE_CANVAS,
  type SimilarityLineDrawingContext,
} from './similarityLineDrawing';
import type { SimilarityLineBatch } from './similarityLinePlan';

const PHONE_SIZE = { width: PHONE_GRAPH_CANVAS_RECT.width, height: PHONE_GRAPH_CANVAS_RECT.height };
const ZOOMED_VIEW_BOX = { x: 200, y: 100, width: GRAPH_WIDTH / 2, height: GRAPH_HEIGHT / 2 };

interface RecordedStroke {
  alpha: number;
  width: number;
  dash: number[];
  moves: [number, number][];
}

/** Records strokes the way a 2D context would draw them (jsdom has no canvas). */
function recordingContext() {
  const strokes: RecordedStroke[] = [];
  let moves: [number, number][] = [];
  let dash: number[] = [];
  const context = {
    canvas: { width: PHONE_SIZE.width * 2, height: PHONE_SIZE.height * 2 },
    strokeStyle: '', globalAlpha: 1, lineWidth: 1, lineCap: 'butt',
    setTransform: () => undefined,
    clearRect: () => undefined,
    beginPath: () => { moves = []; },
    moveTo: (x: number, y: number) => { moves.push([x, y]); },
    lineTo: () => undefined,
    setLineDash: (pattern: number[]) => { dash = pattern; },
    stroke() { strokes.push({ alpha: this.globalAlpha, width: this.lineWidth, dash, moves }); },
  };
  return { context: context as unknown as SimilarityLineDrawingContext, strokes };
}

const batch = (opacity: number, dashed: boolean, ...segments: number[]): SimilarityLineBatch => (
  { opacity, dashed, segments: Float32Array.from(segments) }
);

describe('drawSimilarityLineBatches', () => {
  it('places lines where the SVG’s letterboxed meet fit puts the same graph point', () => {
    const svgMatrix = meetFitScreenMatrix(ZOOMED_VIEW_BOX, PHONE_GRAPH_CANVAS_RECT);
    const canvasFit = meetFitTransform(ZOOMED_VIEW_BOX, PHONE_SIZE);
    const graphPoint = { x: 320, y: 250 };
    const svgPoint = applyMatrix(svgMatrix, graphPoint);
    expect(graphPoint.x * canvasFit.scale + canvasFit.translateX).toBeCloseTo(svgPoint.x);
    expect(graphPoint.y * canvasFit.scale + canvasFit.translateY).toBeCloseTo(svgPoint.y);
  });

  it('strokes each batch once, in its style, with zoom-independent widths', () => {
    const { context, strokes } = recordingContext();
    drawSimilarityLineBatches(context, [batch(0.1, false, 250, 200, 300, 250, 260, 210, 280, 240), batch(0.6, true, 250, 200, 400, 300)], {
      viewBox: ZOOMED_VIEW_BOX, size: PHONE_SIZE, pixelRatio: 2, strokeColor: 'rgb(1, 2, 3)',
    });
    expect(strokes.map(({ alpha, width, dash, moves }) => ({ alpha, width, dash, lines: moves.length }))).toEqual([
      { alpha: 0.1, width: SIMILARITY_LINE_CANVAS.plainLineWidthPx, dash: [], lines: 2 },
      { alpha: 0.6, width: SIMILARITY_LINE_CANVAS.dashedLineWidthPx, dash: [...SIMILARITY_LINE_CANVAS.dashPatternPx], lines: 1 },
    ]);
  });

  it('skips lines entirely off screen and batches with nothing left to draw', () => {
    const { context, strokes } = recordingContext();
    const offScreenLeft = [0, 0, 10, 10];
    const crossingTheView = [0, 300, 1000, 300];
    drawSimilarityLineBatches(context, [batch(0.1, false, ...offScreenLeft), batch(0.2, false, ...offScreenLeft, ...crossingTheView)], {
      viewBox: ZOOMED_VIEW_BOX, size: PHONE_SIZE, pixelRatio: 1, strokeColor: 'red',
    });
    expect(strokes).toHaveLength(1);
    expect(strokes[0].moves).toHaveLength(1);
  });

  it('caps the device pixel ratio for low-end phones', () => {
    expect(cappedPixelRatio(2.625)).toBe(SIMILARITY_LINE_CANVAS.maxPixelRatio);
    expect(cappedPixelRatio(1.5)).toBe(1.5);
    expect(cappedPixelRatio(0)).toBe(1);
  });
});
