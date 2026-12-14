import { describe, expect, it } from 'vitest';
import { GRAPH_HEIGHT, GRAPH_MAX_ZOOM, GRAPH_MIN_ZOOM, GRAPH_WIDTH, type GraphCamera } from '../graphGeometry';
import { applyMatrix, meetFitScreenMatrix, type ClientRectBox } from './svgMeetFitTestStubs';
import {
  boundsOfPoints, fitCameraToGraphBounds, NO_SCREEN_INSETS, screenPixelsPerGraphUnit,
  visibleGraphRect, type GraphRect, type ScreenInsets, type ScreenSize,
} from './graphViewport';

/** Width-bound phone canvas: the 1000-unit viewBox fills the width, so height overhangs symmetrically. */
const PHONE_CANVAS: ScreenSize = { width: 384, height: 393 };
const PHONE_PIXELS_PER_UNIT = 384 / GRAPH_WIDTH;
const PHONE_CANVAS_RECT: ClientRectBox = { left: 0, top: 0, width: PHONE_CANVAS.width, height: PHONE_CANVAS.height };
const DESKTOP_CANVAS: ScreenSize = { width: 1000, height: 720 };
const INITIAL_CAMERA: GraphCamera = { x: 0, y: 0, zoom: 1 };

const COORDINATE_TOLERANCE = 1e-6;
const FIT_MARGIN_PX = 16;
const NO_MARGIN_PX = 0;
/** 96 screen px is 250 graph units on the phone canvas, a bottom toolbar's worth of space. */
const TOOLBAR_INSET_PX = 96;
const TOOLBAR_INSET_GRAPH_UNITS = 250;
const LEFT_INSET_PX = 38.4;
const LEFT_INSET_GRAPH_UNITS = 100;
/** Mirrors GRAPH_FIT_MIN_EXTENT_FRACTION in graphViewport.ts: fitting frames at least 30% of each axis. */
const MIN_EXTENT_FRACTION = 0.3;

const INSETS_WITH_TOOLBAR: ScreenInsets = { ...NO_SCREEN_INSETS, bottom: TOOLBAR_INSET_PX };

function viewBoxOf(camera: GraphCamera) {
  return { x: camera.x, y: camera.y, width: GRAPH_WIDTH / camera.zoom, height: GRAPH_HEIGHT / camera.zoom };
}

function cornersOf(rect: GraphRect) {
  return [
    { x: rect.left, y: rect.top },
    { x: rect.right, y: rect.top },
    { x: rect.left, y: rect.bottom },
    { x: rect.right, y: rect.bottom },
  ];
}

function expectPointInside(point: { x: number; y: number }, rect: GraphRect) {
  expect(point.x).toBeGreaterThanOrEqual(rect.left - COORDINATE_TOLERANCE);
  expect(point.x).toBeLessThanOrEqual(rect.right + COORDINATE_TOLERANCE);
  expect(point.y).toBeGreaterThanOrEqual(rect.top - COORDINATE_TOLERANCE);
  expect(point.y).toBeLessThanOrEqual(rect.bottom + COORDINATE_TOLERANCE);
}

function insetsPlusMargin(insets: ScreenInsets, marginPx: number): ScreenInsets {
  return {
    top: insets.top + marginPx,
    right: insets.right + marginPx,
    bottom: insets.bottom + marginPx,
    left: insets.left + marginPx,
  };
}

describe('screenPixelsPerGraphUnit', () => {
  it('is width-bound on a phone canvas and scales with zoom', () => {
    expect(screenPixelsPerGraphUnit(INITIAL_CAMERA, PHONE_CANVAS)).toBeCloseTo(PHONE_PIXELS_PER_UNIT, 10);
    expect(screenPixelsPerGraphUnit({ ...INITIAL_CAMERA, zoom: 2 }, PHONE_CANVAS)).toBeCloseTo(2 * PHONE_PIXELS_PER_UNIT, 10);
  });

  it('is height-bound on a short, wide canvas', () => {
    // 1000 wide by 360 tall: height gives 0.5 px per unit, width would give 1.
    expect(screenPixelsPerGraphUnit(INITIAL_CAMERA, { width: 1000, height: 360 })).toBeCloseTo(0.5, 10);
  });
});

describe('visibleGraphRect', () => {
  it('spans the full 0..1000 width on a phone canvas and overhangs above and below the viewBox', () => {
    const rect = visibleGraphRect(INITIAL_CAMERA, PHONE_CANVAS);

    expect(rect.left).toBeCloseTo(0, 6);
    expect(rect.right).toBeCloseTo(GRAPH_WIDTH, 6);
    // 393 / 0.384 = 1023.4375 graph units tall, centred on the 720-unit viewBox.
    expect(rect.top).toBeCloseTo(-151.71875, 6);
    expect(rect.bottom).toBeCloseTo(GRAPH_HEIGHT + 151.71875, 6);
    expect((rect.top + rect.bottom) / 2).toBeCloseTo(GRAPH_HEIGHT / 2, 6);
  });

  it('letterboxes horizontally on a tall canvas and leaves the width exactly the viewBox', () => {
    const rect = visibleGraphRect(INITIAL_CAMERA, { width: 1000, height: 1440 });

    expect(rect.left).toBeCloseTo(0, 6);
    expect(rect.right).toBeCloseTo(GRAPH_WIDTH, 6);
    expect(rect.top).toBeCloseTo(-360, 6);
    expect(rect.bottom).toBeCloseTo(GRAPH_HEIGHT + 360, 6);
  });

  it('shrinks by inset / pixelsPerUnit on each edge', () => {
    const plain = visibleGraphRect(INITIAL_CAMERA, PHONE_CANVAS);
    const inset = visibleGraphRect(INITIAL_CAMERA, PHONE_CANVAS, INSETS_WITH_TOOLBAR);

    expect(inset.bottom).toBeCloseTo(plain.bottom - TOOLBAR_INSET_GRAPH_UNITS, 6);
    expect(inset.top).toBeCloseTo(plain.top, 6);
    expect(inset.left).toBeCloseTo(plain.left, 6);
    expect(inset.right).toBeCloseTo(plain.right, 6);

    const leftInset = visibleGraphRect(INITIAL_CAMERA, PHONE_CANVAS, { ...NO_SCREEN_INSETS, left: LEFT_INSET_PX });
    expect(leftInset.left).toBeCloseTo(plain.left + LEFT_INSET_GRAPH_UNITS, 6);
  });

  it('matches the meet-fit CTM: the visible rect corners map to the canvas corners', () => {
    const cameras: GraphCamera[] = [INITIAL_CAMERA, { x: 120, y: -40, zoom: 2.5 }];

    for (const camera of cameras) {
      const rect = visibleGraphRect(camera, PHONE_CANVAS);
      const matrix = meetFitScreenMatrix(viewBoxOf(camera), PHONE_CANVAS_RECT);

      const topLeft = applyMatrix(matrix, { x: rect.left, y: rect.top });
      const bottomRight = applyMatrix(matrix, { x: rect.right, y: rect.bottom });

      expect(topLeft.x).toBeCloseTo(0, 6);
      expect(topLeft.y).toBeCloseTo(0, 6);
      expect(bottomRight.x).toBeCloseTo(PHONE_CANVAS.width, 6);
      expect(bottomRight.y).toBeCloseTo(PHONE_CANVAS.height, 6);
    }
  });
});

describe('boundsOfPoints', () => {
  it('returns null for no points', () => {
    expect(boundsOfPoints([])).toBeNull();
  });

  it('returns the min and max corners of the points', () => {
    expect(boundsOfPoints([{ x: 10, y: 80 }, { x: -5, y: 30 }, { x: 40, y: 60 }])).toEqual({
      left: -5, top: 30, right: 40, bottom: 80,
    });
  });
});

describe('fitCameraToGraphBounds', () => {
  const bounds: GraphRect = { left: 200, top: 150, right: 700, bottom: 500 };

  it('keeps every bounds corner inside the visible rect, respecting the margin', () => {
    const camera = fitCameraToGraphBounds(bounds, PHONE_CANVAS, INSETS_WITH_TOOLBAR, FIT_MARGIN_PX);
    const marginRect = visibleGraphRect(camera, PHONE_CANVAS, insetsPlusMargin(INSETS_WITH_TOOLBAR, FIT_MARGIN_PX));

    for (const corner of cornersOf(bounds)) expectPointInside(corner, marginRect);
  });

  it('fills the limiting axis exactly to the margin (width-bound here)', () => {
    const camera = fitCameraToGraphBounds(bounds, PHONE_CANVAS, INSETS_WITH_TOOLBAR, FIT_MARGIN_PX);
    const matrix = meetFitScreenMatrix(viewBoxOf(camera), PHONE_CANVAS_RECT);
    const screenLeft = applyMatrix(matrix, { x: bounds.left, y: bounds.top }).x;
    const screenRight = applyMatrix(matrix, { x: bounds.right, y: bounds.top }).x;

    // 384 px minus two 16 px margins = 352 px usable width.
    expect(screenRight - screenLeft).toBeCloseTo(PHONE_CANVAS.width - 2 * FIT_MARGIN_PX, 6);
  });

  it('centres the bounds in the inset area', () => {
    const camera = fitCameraToGraphBounds(bounds, PHONE_CANVAS, INSETS_WITH_TOOLBAR, FIT_MARGIN_PX);
    const insetRect = visibleGraphRect(camera, PHONE_CANVAS, INSETS_WITH_TOOLBAR);

    expect((insetRect.left + insetRect.right) / 2).toBeCloseTo((bounds.left + bounds.right) / 2, 6);
    expect((insetRect.top + insetRect.bottom) / 2).toBeCloseTo((bounds.top + bounds.bottom) / 2, 6);
  });

  it('clamps zoom to GRAPH_MIN_ZOOM when the bounds are far larger than the canvas', () => {
    const hugeBounds: GraphRect = { left: 0, top: 0, right: 10000, bottom: 10000 };

    const camera = fitCameraToGraphBounds(hugeBounds, PHONE_CANVAS, NO_SCREEN_INSETS, FIT_MARGIN_PX);

    expect(camera.zoom).toBe(GRAPH_MIN_ZOOM);
  });

  it('keeps zoom within [GRAPH_MIN_ZOOM, GRAPH_MAX_ZOOM] for a single point', () => {
    const point: GraphRect = { left: 500, top: 360, right: 500, bottom: 360 };

    const camera = fitCameraToGraphBounds(point, DESKTOP_CANVAS, NO_SCREEN_INSETS, NO_MARGIN_PX);

    expect(camera.zoom).toBeLessThan(GRAPH_MAX_ZOOM);
    expect(camera.zoom).toBeGreaterThanOrEqual(GRAPH_MIN_ZOOM);
  });

  it('frames a single point at the minimum extent instead of the maximum zoom', () => {
    const point: GraphRect = { left: 500, top: 360, right: 500, bottom: 360 };

    const camera = fitCameraToGraphBounds(point, DESKTOP_CANVAS, NO_SCREEN_INSETS, NO_MARGIN_PX);

    // On a 1000x720 canvas with no margin, a 30% extent on each axis is the binding limit: zoom = 1 / 0.3.
    expect(camera.zoom).toBeCloseTo(1 / MIN_EXTENT_FRACTION, 6);
  });
});
