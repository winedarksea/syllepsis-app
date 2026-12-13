// How much to enlarge node marks and labels so they keep their designed on-screen size. The graph
// is drawn in a fixed 1000-unit-wide space and the SVG scales it to fit: on a 390px phone one unit
// is under half a pixel, so a 13-unit label renders at about 5px. Dividing by the on-screen scale
// restores the designed size; it never shrinks below 1, so zooming in still enlarges labels as it
// always has on desktop.

import { useEffect, useState, type RefObject } from 'react';
import { GRAPH_HEIGHT, GRAPH_WIDTH } from '../graphGeometry';

/** Past this, enlarged marks would cover the map at very small sizes (a split-screen sliver). */
export const GRAPH_MARK_SCALE_MAX = 4;

interface SvgSize {
  width: number;
  height: number;
}

/** Screen pixels per graph unit at zoom 1, as the SVG's default "meet" fit scales it. */
function screenPixelsPerGraphUnitAtFit(size: SvgSize): number {
  return Math.min(size.width / GRAPH_WIDTH, size.height / GRAPH_HEIGHT);
}

export function graphMarkScale(size: SvgSize | null, zoom: number): number {
  if (!size || size.width <= 0 || size.height <= 0) return 1;
  const screenPixelsPerUnit = screenPixelsPerGraphUnitAtFit(size) * zoom;
  return Math.min(GRAPH_MARK_SCALE_MAX, Math.max(1, 1 / screenPixelsPerUnit));
}

function measuredSize(element: Element | null): SvgSize | null {
  const rect = element?.getBoundingClientRect();
  return rect ? { width: rect.width, height: rect.height } : null;
}

export function useGraphMarkScale(svgRef: RefObject<SVGSVGElement | null>, zoom: number): number {
  const [size, setSize] = useState<SvgSize | null>(null);
  useEffect(() => {
    const svg = svgRef.current;
    setSize(measuredSize(svg));
    if (!svg || typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(() => setSize(measuredSize(svg)));
    observer.observe(svg);
    return () => observer.disconnect();
  }, [svgRef]);
  return graphMarkScale(size, zoom);
}
