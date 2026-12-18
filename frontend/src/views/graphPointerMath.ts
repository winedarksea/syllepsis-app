import { svgClientPoint, type GraphScreenPoint } from './graphInteraction';

/** Wheel zoom factor per deltaY unit: factor = exp(-deltaY * this). */
export const WHEEL_ZOOM_SENSITIVITY = 0.0015;

/** The SVG's viewBox in user units, as rendered when the pointer event arrived. */
export interface SvgViewBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

// The viewBox is fit uniformly (xMidYMid meet), so a client pixel is the same number of user
// units on both axes and the drawing may be letterboxed. Scaling by the element rect per axis gets
// that wrong on any aspect other than the viewBox's (on a 384×529 phone vertical pan tracked
// ~0.5×). The CTM carries the real fit; the rect stretch is only for a missing CTM (jsdom).
export function clientPointToSvgUser(
  svg: SVGSVGElement,
  client: GraphScreenPoint,
  viewBox: SvgViewBox,
): GraphScreenPoint {
  const userPoint = svgClientPoint(svg, client.x, client.y);
  if (userPoint) return userPoint;
  const rect = svg.getBoundingClientRect();
  return {
    x: viewBox.x + (client.x - rect.left) / rect.width * viewBox.width,
    y: viewBox.y + (client.y - rect.top) / rect.height * viewBox.height,
  };
}

/** A pointer movement in user units. Both endpoints go through the same CTM, so the delta is
 * exact for the rendered viewBox regardless of letterboxing. */
export function clientDeltaToSvgUser(
  svg: SVGSVGElement,
  from: GraphScreenPoint,
  to: GraphScreenPoint,
  viewBox: SvgViewBox,
): GraphScreenPoint {
  const start = clientPointToSvgUser(svg, from, viewBox);
  const end = clientPointToSvgUser(svg, to, viewBox);
  return { x: end.x - start.x, y: end.y - start.y };
}

export function midpointOf(first: GraphScreenPoint, second: GraphScreenPoint): GraphScreenPoint {
  return { x: (first.x + second.x) / 2, y: (first.y + second.y) / 2 };
}

/** A graph point read through the rendered camera's CTM, re-expressed for another camera (one with
 * input still queued). The viewBox keeps the graph's aspect at every zoom, so the meet-fit letterbox
 * offset is the same for both: (point - camera) × zoom is the same screen offset in each. */
export function rebaseSvgUserPoint(
  point: GraphScreenPoint,
  renderedCamera: { x: number; y: number; zoom: number },
  targetCamera: { x: number; y: number; zoom: number },
): GraphScreenPoint {
  const zoomRatio = renderedCamera.zoom / targetCamera.zoom;
  return {
    x: targetCamera.x + (point.x - renderedCamera.x) * zoomRatio,
    y: targetCamera.y + (point.y - renderedCamera.y) * zoomRatio,
  };
}
