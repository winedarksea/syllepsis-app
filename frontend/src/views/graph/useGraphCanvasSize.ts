// The canvas's measured size and the strip its floating tools cover along the bottom, kept live
// with a ResizeObserver (rotation, split screen, the member panel resizing, larger Android text).

import { useLayoutEffect, useState, type RefObject } from 'react';
import { NO_SCREEN_INSETS, type ScreenInsets, type ScreenSize } from './graphViewport';

export interface GraphCanvasSize {
  size: ScreenSize | null;
  /** Screen px covered by the tools, measured from the canvas's bottom edge to their top. */
  insets: ScreenInsets;
}

function measure(svg: SVGSVGElement | null, tools: HTMLElement | null): GraphCanvasSize {
  const svgRect = svg?.getBoundingClientRect();
  if (!svgRect) return { size: null, insets: NO_SCREEN_INSETS };
  const toolsRect = tools?.getBoundingClientRect();
  const bottom = toolsRect && toolsRect.height > 0 ? Math.max(0, svgRect.bottom - toolsRect.top) : 0;
  return { size: { width: svgRect.width, height: svgRect.height }, insets: { ...NO_SCREEN_INSETS, bottom } };
}

function sameMeasurement(a: GraphCanvasSize, b: GraphCanvasSize): boolean {
  return a.size?.width === b.size?.width && a.size?.height === b.size?.height && a.insets.bottom === b.insets.bottom;
}

export function useGraphCanvasSize(
  svgRef: RefObject<SVGSVGElement | null>,
  toolsRef: RefObject<HTMLElement | null>,
): GraphCanvasSize {
  const [measured, setMeasured] = useState<GraphCanvasSize>({ size: null, insets: NO_SCREEN_INSETS });
  // Measured before paint, so the first frame can already be fitted instead of jumping to it.
  useLayoutEffect(() => {
    const svg = svgRef.current;
    const tools = toolsRef.current;
    // Keep the previous object when nothing moved, so memoised placement does not rerun.
    const update = () => {
      const next = measure(svg, tools);
      setMeasured((current) => (sameMeasurement(current, next) ? current : next));
    };
    update();
    if (!svg || typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(update);
    observer.observe(svg);
    if (tools) observer.observe(tools);
    return () => observer.disconnect();
  }, [svgRef, toolsRef]);
  return measured;
}
