// How much to enlarge node marks and labels so they keep their designed on-screen size. The graph
// is drawn in a fixed 1000-unit-wide space and the SVG scales it to fit: on a 390px phone one unit
// is under half a pixel, so a 13-unit label renders at about 5px. Dividing by the on-screen scale
// restores the designed size; it never shrinks below 1, so zooming in still enlarges labels as it
// always has on desktop.

import { GRAPH_HEIGHT, GRAPH_WIDTH } from '../graphGeometry';
import type { ScreenSize } from './graphViewport';

/** Past this, enlarged marks would cover the map at very small sizes (a split-screen sliver). */
export const GRAPH_MARK_SCALE_MAX = 4;

/** Screen pixels per graph unit at zoom 1, as the SVG's default "meet" fit scales it. */
function screenPixelsPerGraphUnitAtFit(size: ScreenSize): number {
  return Math.min(size.width / GRAPH_WIDTH, size.height / GRAPH_HEIGHT);
}

export function graphMarkScale(size: ScreenSize | null, zoom: number): number {
  if (!size || size.width <= 0 || size.height <= 0) return 1;
  const screenPixelsPerUnit = screenPixelsPerGraphUnitAtFit(size) * zoom;
  return Math.min(GRAPH_MARK_SCALE_MAX, Math.max(1, 1 / screenPixelsPerUnit));
}
