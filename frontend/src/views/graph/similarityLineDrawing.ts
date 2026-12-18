// Draws a similarity-line plan on a 2D canvas laid exactly under the Graph's SVG. The SVG fits its
// viewBox with the default preserveAspectRatio (xMidYMid meet): one uniform scale, centred, so the
// drawing may be letterboxed. The canvas repeats that fit, so a line ends on the SVG's node marks
// at any canvas aspect.

import type { SvgViewBox } from '../graphPointerMath';
import type { ScreenSize } from './graphViewport';
import type { SimilarityLineBatch } from './similarityLinePlan';

export const SIMILARITY_LINE_CANVAS = {
  /** Widths and dashes in CSS px, the same at any zoom (the SVG lines were non-scaling strokes). */
  plainLineWidthPx: 0.75,
  dashedLineWidthPx: 1,
  dashPatternPx: [3, 3] as readonly number[],
  /** Above 2 device pixels per CSS pixel a 0.75 px line looks no different, while the backing store
   * (and every redraw) grows with the square: low-end phones report 2.6 or more. */
  maxPixelRatio: 2,
} as const;

const NO_DASH: number[] = [];
/** A batch's segments are flat x1, y1, x2, y2 runs. */
const SEGMENT_STRIDE = 4;

/** Client px = graph units × scale + translate, measured from the canvas's top-left corner. */
export interface MeetFitTransform {
  scale: number;
  translateX: number;
  translateY: number;
}

export function meetFitTransform(viewBox: SvgViewBox, size: ScreenSize): MeetFitTransform {
  const scale = Math.min(size.width / viewBox.width, size.height / viewBox.height);
  return {
    scale,
    translateX: (size.width - viewBox.width * scale) / 2 - viewBox.x * scale,
    translateY: (size.height - viewBox.height * scale) / 2 - viewBox.y * scale,
  };
}

export function cappedPixelRatio(devicePixelRatio: number): number {
  if (!(devicePixelRatio > 0)) return 1;
  return Math.min(SIMILARITY_LINE_CANVAS.maxPixelRatio, devicePixelRatio);
}

/** The part of CanvasRenderingContext2D the drawing uses, so tests can record it (jsdom has none). */
export type SimilarityLineDrawingContext = Pick<
  CanvasRenderingContext2D,
  'canvas' | 'setTransform' | 'clearRect' | 'beginPath' | 'moveTo' | 'lineTo' | 'stroke' | 'setLineDash'
  | 'strokeStyle' | 'globalAlpha' | 'lineWidth' | 'lineCap'
>;

export interface SimilarityLineFrame {
  viewBox: SvgViewBox;
  /** The canvas's CSS size: the SVG's box. */
  size: ScreenSize;
  /** Backing-store pixels per CSS px (already capped). */
  pixelRatio: number;
  /** The resolved line colour (the theme's secondary colour). */
  strokeColor: string;
}

/** Clears the canvas and strokes each batch as one path. Lines entirely off screen are skipped, so
 * a zoomed-in view draws only what it shows. Where two lines of one batch cross, the crossing is
 * painted once, not twice as two separate SVG lines were. */
export function drawSimilarityLineBatches(
  context: SimilarityLineDrawingContext,
  batches: readonly SimilarityLineBatch[],
  frame: SimilarityLineFrame,
): void {
  const { size, pixelRatio } = frame;
  // The backing store's own size: CSS size × ratio is fractional, and would leave an edge uncleared.
  context.setTransform(1, 0, 0, 1, 0, 0);
  context.clearRect(0, 0, context.canvas.width, context.canvas.height);
  if (batches.length === 0) return;
  context.setTransform(pixelRatio, 0, 0, pixelRatio, 0, 0);
  const { scale, translateX, translateY } = meetFitTransform(frame.viewBox, size);
  // A line's round cap reaches past its end by half its width; keep lines whose cap shows.
  const margin = SIMILARITY_LINE_CANVAS.dashedLineWidthPx;
  const left = -margin;
  const top = -margin;
  const right = size.width + margin;
  const bottom = size.height + margin;
  context.strokeStyle = frame.strokeColor;
  context.lineCap = 'round';
  for (const batch of batches) {
    context.globalAlpha = batch.opacity;
    context.lineWidth = batch.dashed ? SIMILARITY_LINE_CANVAS.dashedLineWidthPx : SIMILARITY_LINE_CANVAS.plainLineWidthPx;
    context.setLineDash(batch.dashed ? [...SIMILARITY_LINE_CANVAS.dashPatternPx] : NO_DASH);
    context.beginPath();
    let drawnLines = 0;
    const segments = batch.segments;
    for (let index = 0; index < segments.length; index += SEGMENT_STRIDE) {
      const x1 = segments[index] * scale + translateX;
      const y1 = segments[index + 1] * scale + translateY;
      const x2 = segments[index + 2] * scale + translateX;
      const y2 = segments[index + 3] * scale + translateY;
      if ((x1 < left && x2 < left) || (x1 > right && x2 > right)) continue;
      if ((y1 < top && y2 < top) || (y1 > bottom && y2 > bottom)) continue;
      context.moveTo(x1, y1);
      context.lineTo(x2, y2);
      drawnLines += 1;
    }
    if (drawnLines > 0) context.stroke();
  }
  context.globalAlpha = 1;
}
