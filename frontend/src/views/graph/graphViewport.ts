// Screen-to-graph geometry for the whole canvas, not just the viewBox. The <svg> keeps the default
// preserveAspectRatio (xMidYMid meet), so on a phone the 1000×720 graph is letterboxed and the map
// shows graph space above and below the viewBox too. Fitting and label placement use the rect the
// user actually sees, minus the floating tools along the bottom edge.

import {
  GRAPH_HEIGHT, GRAPH_MAX_ZOOM, GRAPH_MIN_ZOOM, GRAPH_WIDTH, type GraphCamera, type GraphPoint,
} from '../graphGeometry';

export interface GraphRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface ScreenSize {
  width: number;
  height: number;
}

/** Screen pixels covered by floating controls, kept clear of fitted nodes and placed labels. */
export interface ScreenInsets {
  top: number;
  right: number;
  bottom: number;
  left: number;
}

export const NO_SCREEN_INSETS: ScreenInsets = { top: 0, right: 0, bottom: 0, left: 0 };

/** Fitting never frames less than this share of the graph on an axis, so a lone note or a tight
 * pair is shown in context instead of blown up to the maximum zoom. */
const GRAPH_FIT_MIN_EXTENT_FRACTION = 0.3;

/** Screen pixels per graph unit for a camera: the meet fit of its viewBox into the canvas. */
export function screenPixelsPerGraphUnit(camera: GraphCamera, size: ScreenSize): number {
  return Math.min(size.width / GRAPH_WIDTH, size.height / GRAPH_HEIGHT) * camera.zoom;
}

/** The graph-space rect visible on screen, shrunk by `insets` (screen px). */
export function visibleGraphRect(camera: GraphCamera, size: ScreenSize, insets: ScreenInsets = NO_SCREEN_INSETS): GraphRect {
  const pixelsPerUnit = screenPixelsPerGraphUnit(camera, size);
  const viewBoxWidth = GRAPH_WIDTH / camera.zoom;
  const viewBoxHeight = GRAPH_HEIGHT / camera.zoom;
  // Letterbox: the screen spans more graph units than the viewBox along the looser axis.
  const left = camera.x - (size.width / pixelsPerUnit - viewBoxWidth) / 2;
  const top = camera.y - (size.height / pixelsPerUnit - viewBoxHeight) / 2;
  return {
    left: left + insets.left / pixelsPerUnit,
    top: top + insets.top / pixelsPerUnit,
    right: left + (size.width - insets.right) / pixelsPerUnit,
    bottom: top + (size.height - insets.bottom) / pixelsPerUnit,
  };
}

export function boundsOfPoints(points: readonly GraphPoint[]): GraphRect | null {
  if (points.length === 0) return null;
  const xs = points.map((point) => point.x);
  const ys = points.map((point) => point.y);
  return { left: Math.min(...xs), top: Math.min(...ys), right: Math.max(...xs), bottom: Math.max(...ys) };
}

/**
 * The camera that centres `bounds` in the canvas area left by `insets`, as large as fits with
 * `marginPx` of screen space around it (room for the outermost marks and their titles).
 */
export function fitCameraToGraphBounds(
  bounds: GraphRect,
  size: ScreenSize,
  insets: ScreenInsets,
  marginPx: number,
): GraphCamera {
  const usableWidth = Math.max(1, size.width - insets.left - insets.right - marginPx * 2);
  const usableHeight = Math.max(1, size.height - insets.top - insets.bottom - marginPx * 2);
  const boundsWidth = Math.max(bounds.right - bounds.left, GRAPH_WIDTH * GRAPH_FIT_MIN_EXTENT_FRACTION);
  const boundsHeight = Math.max(bounds.bottom - bounds.top, GRAPH_HEIGHT * GRAPH_FIT_MIN_EXTENT_FRACTION);
  const wantedPixelsPerUnit = Math.min(usableWidth / boundsWidth, usableHeight / boundsHeight);
  const fitPixelsPerUnit = Math.min(size.width / GRAPH_WIDTH, size.height / GRAPH_HEIGHT);
  const zoom = Math.min(GRAPH_MAX_ZOOM, Math.max(GRAPH_MIN_ZOOM, wantedPixelsPerUnit / fitPixelsPerUnit));
  const pixelsPerUnit = fitPixelsPerUnit * zoom;
  // Screen point the bounds' centre should land on, then solve visibleGraphRect for the camera.
  const targetScreenX = insets.left + (size.width - insets.left - insets.right) / 2;
  const targetScreenY = insets.top + (size.height - insets.top - insets.bottom) / 2;
  const centerX = (bounds.left + bounds.right) / 2;
  const centerY = (bounds.top + bounds.bottom) / 2;
  const visibleLeft = centerX - targetScreenX / pixelsPerUnit;
  const visibleTop = centerY - targetScreenY / pixelsPerUnit;
  return {
    x: visibleLeft + (size.width / pixelsPerUnit - GRAPH_WIDTH / zoom) / 2,
    y: visibleTop + (size.height / pixelsPerUnit - GRAPH_HEIGHT / zoom) / 2,
    zoom,
  };
}
