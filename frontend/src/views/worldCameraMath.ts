import {
  WORLD_GROUP_FRAME_HEIGHT_FRACTION, WORLD_GROUP_FRAME_WIDTH_FRACTION, WORLD_MAX_ZOOM, WORLD_MIN_ZOOM,
} from './worldStageConfig';

// Camera over a stage of `width` × `height` user units. (x, y) is the top-left stage point in
// view; the visible window is width/zoom × height/zoom. Zoom never goes below 1, so the window
// always fits inside the stage and the clamp keeps it there.
export interface WorldCamera {
  x: number;
  y: number;
  zoom: number;
}

export interface StageSize {
  width: number;
  height: number;
}

export interface StageBounds {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

export const FITTED_WORLD_CAMERA: WorldCamera = { x: 0, y: 0, zoom: 1 };

export function clampWorldZoom(zoom: number): number {
  return Math.max(WORLD_MIN_ZOOM, Math.min(WORLD_MAX_ZOOM, zoom));
}

export function clampWorldCamera(candidate: WorldCamera, stage: StageSize): WorldCamera {
  const zoom = clampWorldZoom(candidate.zoom);
  return {
    zoom,
    x: Math.max(0, Math.min(stage.width - stage.width / zoom, candidate.x)),
    y: Math.max(0, Math.min(stage.height - stage.height / zoom, candidate.y)),
  };
}

/** Zoom by `factor` keeping the stage point at (fractionX, fractionY) of the view fixed. */
export function zoomWorldCameraAt(
  camera: WorldCamera,
  factor: number,
  fractionX: number,
  fractionY: number,
  stage: StageSize,
): WorldCamera {
  const zoom = clampWorldZoom(camera.zoom * factor);
  const anchorX = camera.x + fractionX * stage.width / camera.zoom;
  const anchorY = camera.y + fractionY * stage.height / camera.zoom;
  return clampWorldCamera({
    zoom,
    x: anchorX - fractionX * stage.width / zoom,
    y: anchorY - fractionY * stage.height / zoom,
  }, stage);
}

/** Center `bounds` in view, zooming in (never out) until they fill the framing fractions.
 * Coincident points keep the current zoom: no zoom level can separate them. */
export function frameWorldStageBounds(camera: WorldCamera, bounds: StageBounds, stage: StageSize): WorldCamera {
  const spanX = bounds.maxX - bounds.minX;
  const spanY = bounds.maxY - bounds.minY;
  const fitZoom = Math.min(
    spanX > 0 ? WORLD_GROUP_FRAME_WIDTH_FRACTION * stage.width / spanX : Infinity,
    spanY > 0 ? WORLD_GROUP_FRAME_HEIGHT_FRACTION * stage.height / spanY : Infinity,
  );
  const zoom = Number.isFinite(fitZoom) ? clampWorldZoom(Math.max(camera.zoom, fitZoom)) : camera.zoom;
  return clampWorldCamera({
    zoom,
    x: (bounds.minX + bounds.maxX - stage.width / zoom) / 2,
    y: (bounds.minY + bounds.maxY - stage.height / zoom) / 2,
  }, stage);
}

/** Screen pixels per stage unit at this camera, for a stage rendered `renderedWidthPx` wide. */
export function screenPixelsPerStageUnit(camera: WorldCamera, renderedWidthPx: number, stage: StageSize): number {
  return renderedWidthPx / stage.width * camera.zoom;
}

/** A stage point's position in pixels from the rendered stage's top-left corner. */
export function stagePointToScreenOffset(
  point: { x: number; y: number },
  camera: WorldCamera,
  renderedSizePx: StageSize,
  stage: StageSize,
): { x: number; y: number } {
  return {
    x: (point.x - camera.x) * camera.zoom * renderedSizePx.width / stage.width,
    y: (point.y - camera.y) * camera.zoom * renderedSizePx.height / stage.height,
  };
}

/** Inverse of stagePointToScreenOffset. */
export function screenOffsetToStagePoint(
  offset: { x: number; y: number },
  camera: WorldCamera,
  renderedSizePx: StageSize,
  stage: StageSize,
): { x: number; y: number } {
  return {
    x: camera.x + offset.x / renderedSizePx.width * stage.width / camera.zoom,
    y: camera.y + offset.y / renderedSizePx.height * stage.height / camera.zoom,
  };
}

export interface PointerGestureGeometry {
  /** Midpoint of the active pointers, in pixels from the stage's top-left corner. */
  x: number;
  y: number;
  /** Distance between the first two pointers; 0 for a single pointer. */
  spread: number;
}

/** Camera after a pan/pinch that started at `origin` over `base` and is now at `current`:
 * the stage point under the starting midpoint stays under the current midpoint, and the zoom
 * scales by the change in finger spread. */
export function cameraForPointerGesture(
  base: WorldCamera,
  origin: PointerGestureGeometry,
  current: PointerGestureGeometry,
  renderedSizePx: StageSize,
  stage: StageSize,
): WorldCamera {
  const zoom = clampWorldZoom(base.zoom * (origin.spread > 0 && current.spread > 0 ? current.spread / origin.spread : 1));
  const unitsPerPxX = stage.width / renderedSizePx.width;
  const unitsPerPxY = stage.height / renderedSizePx.height;
  return clampWorldCamera({
    zoom,
    x: base.x + unitsPerPxX * (origin.x / base.zoom - current.x / zoom),
    y: base.y + unitsPerPxY * (origin.y / base.zoom - current.y / zoom),
  }, stage);
}
