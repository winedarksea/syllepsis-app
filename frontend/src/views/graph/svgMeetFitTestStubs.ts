// jsdom has no SVG layout. These stubs give an <svg> the screen CTM a browser computes for the
// default preserveAspectRatio (xMidYMid meet): one uniform scale, the drawing centred, letterboxed.
// The matrix is derived from the element's current viewBox, so camera changes show up in it.

import type { GraphScreenPoint } from '../graphInteraction';
import type { SvgViewBox } from '../graphPointerMath';

export interface ClientRectBox {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** The Galaxy A03s graph canvas the reviewer measured (384 px wide WebView). */
export const PHONE_GRAPH_CANVAS_RECT: ClientRectBox = { left: 0, top: 0, width: 384, height: 529 };

export interface ScaleTranslateMatrix {
  a: number;
  b: number;
  c: number;
  d: number;
  e: number;
  f: number;
  inverse(): ScaleTranslateMatrix;
}

export function scaleTranslateMatrix(scale: number, translateX: number, translateY: number): ScaleTranslateMatrix {
  return {
    a: scale, b: 0, c: 0, d: scale, e: translateX, f: translateY,
    inverse: () => scaleTranslateMatrix(1 / scale, -translateX / scale, -translateY / scale),
  };
}

export function meetFitScreenMatrix(viewBox: SvgViewBox, rect: ClientRectBox): ScaleTranslateMatrix {
  const scale = Math.min(rect.width / viewBox.width, rect.height / viewBox.height);
  const letterboxX = (rect.width - viewBox.width * scale) / 2;
  const letterboxY = (rect.height - viewBox.height * scale) / 2;
  return scaleTranslateMatrix(
    scale,
    rect.left + letterboxX - viewBox.x * scale,
    rect.top + letterboxY - viewBox.y * scale,
  );
}

export function applyMatrix(matrix: ScaleTranslateMatrix, point: GraphScreenPoint): GraphScreenPoint {
  return { x: point.x * matrix.a + matrix.e, y: point.y * matrix.d + matrix.f };
}

export function parseViewBox(value: string | null): SvgViewBox {
  const [x, y, width, height] = (value ?? '').trim().split(/\s+/).map(Number);
  return { x, y, width, height };
}

function domRectOf(rect: ClientRectBox): DOMRect {
  return {
    ...rect, x: rect.left, y: rect.top, right: rect.left + rect.width, bottom: rect.top + rect.height,
    toJSON: () => ({}),
  } as DOMRect;
}

function createStubSvgPoint() {
  return {
    x: 0,
    y: 0,
    matrixTransform(this: GraphScreenPoint, matrix: ScaleTranslateMatrix) {
      return applyMatrix(matrix, this);
    },
  };
}

/** A detached stand-in for an <svg> with a fixed viewBox, for pure pointer-math tests. */
export function meetFitSvgStub(viewBox: SvgViewBox, rect: ClientRectBox = PHONE_GRAPH_CANVAS_RECT): SVGSVGElement {
  return {
    getScreenCTM: () => meetFitScreenMatrix(viewBox, rect),
    createSVGPoint: createStubSvgPoint,
    getBoundingClientRect: () => domRectOf(rect),
  } as unknown as SVGSVGElement;
}

/** Patches SVGElement.prototype so every rendered <svg> lays out at `rect` with a meet fit. */
export function installMeetFitSvgLayout(rect: ClientRectBox = PHONE_GRAPH_CANVAS_RECT) {
  const define = (name: string, value: unknown) =>
    Object.defineProperty(SVGElement.prototype, name, { configurable: true, value });
  define('getBoundingClientRect', () => domRectOf(rect));
  define('getScreenCTM', function getScreenCTM(this: SVGElement) {
    return meetFitScreenMatrix(parseViewBox(this.getAttribute('viewBox')), rect);
  });
  define('createSVGPoint', createStubSvgPoint);
  define('setPointerCapture', () => undefined);
  define('releasePointerCapture', () => undefined);
  define('hasPointerCapture', () => true);
}
