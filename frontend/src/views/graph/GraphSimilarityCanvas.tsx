// The Graph's similarity lines, drawn on a canvas stacked between the cluster-region SVG and the
// SVG of book-order and link edges, titles and notes (see GraphCanvas). Pointer events pass through.
//
// Drawn in a layout effect, in the same commit as the SVG's new viewBox: a draw a frame later would
// visibly detach the lines from the notes during a pan. The camera commits at most once per
// animation frame (useFrameCoalescedCamera), so that is one draw per frame; other inputs (analysis,
// selection, size, theme, pixel ratio) change rarely, each with one draw.

import { memo, useEffect, useLayoutEffect, useRef } from 'react';
import type { SvgViewBox } from '../graphPointerMath';
import type { ScreenSize } from './graphViewport';
import { cappedPixelRatio, drawSimilarityLineBatches } from './similarityLineDrawing';
import { describeSimilarityLineBatches, type SimilarityLineBatch } from './similarityLinePlan';
import { useDevicePixelRatio } from './useDevicePixelRatio';
import { useThemeResolvedColor } from './useThemeResolvedColor';

interface GraphSimilarityCanvasProps {
  batches: readonly SimilarityLineBatch[];
  /** The SVG's rendered viewBox; a new object only when the camera moved. */
  viewBox: SvgViewBox;
  /** The SVG's measured CSS size, which this canvas covers exactly. */
  size: ScreenSize | null;
}

export const GraphSimilarityCanvas = memo(function GraphSimilarityCanvas({
  batches, viewBox, size,
}: GraphSimilarityCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const strokeColor = useThemeResolvedColor(canvasRef);
  const devicePixelRatio = useDevicePixelRatio();

  useLayoutEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !size || size.width <= 0 || size.height <= 0 || !strokeColor) return;
    const pixelRatio = cappedPixelRatio(devicePixelRatio);
    const backingWidth = Math.round(size.width * pixelRatio);
    const backingHeight = Math.round(size.height * pixelRatio);
    // Assigning a size reallocates and clears the backing store even when unchanged.
    if (canvas.width !== backingWidth) canvas.width = backingWidth;
    if (canvas.height !== backingHeight) canvas.height = backingHeight;
    // Null in jsdom, and on a WebView that has run out of canvas memory: the map stays usable.
    const context = canvas.getContext('2d');
    if (!context) return;
    drawSimilarityLineBatches(context, batches, { viewBox, size, pixelRatio, strokeColor });
  }, [batches, viewBox, size, strokeColor, devicePixelRatio]);

  // Release the backing store on unmount: a phone-sized 2× canvas holds a few MB the WebView
  // otherwise keeps until garbage collection.
  useEffect(() => {
    const canvas = canvasRef.current;
    return () => {
      if (!canvas) return;
      canvas.width = 0;
      canvas.height = 0;
    };
  }, []);

  return (
    <canvas
      ref={canvasRef}
      className="gv-similarity-canvas"
      aria-hidden="true"
      data-line-batches={describeSimilarityLineBatches(batches)}
    />
  );
});
