// Automatic title placement for the graph: each title tries the sides of its anchor in order, then
// a two-line wrap, and is left out when nothing fits. Requests arrive in priority order (selected
// note, cluster names, the selected cluster's notes, the rest), so crowding drops the least useful
// titles first. Boxes are tested against node marks, already placed titles and the visible area.
//
// Units: anchors, obstacles and bounds are graph units. Text sizes, clearances and the returned
// boxes are label-local units, which the canvas renders inside a scale(markScale) group, so the
// placement keeps its shape while a pinch rescales the marks. unitsPerLocal converts between them.

import type { GraphPoint } from '../graphGeometry';
import type { GraphRect } from './graphViewport';

export type GraphLabelSide =
  | 'right' | 'left' | 'above' | 'below'
  | 'above-right' | 'above-left' | 'below-right' | 'below-left';

export type GraphLabelFont = 'note' | 'note-strong' | 'cluster';

export interface GraphLabelRequest {
  key: string;
  anchor: GraphPoint;
  text: string;
  font: GraphLabelFont;
  /** Local units between the anchor and the near edge of the title (the mark's radius and a gap). */
  clearance: number;
  sides: readonly GraphLabelSide[];
  canWrap: boolean;
  /** Shorten with an ellipsis as a last resort (the selected note must keep some title). */
  canTruncate: boolean;
  /** Transient (hover): if no side is free, overlap rather than show nothing. Never displaces. */
  force?: boolean;
  /** The title's own mark, one of the obstacles by identity. `clearance` already keeps the title
   * off it; testing it too would wrongly reject diagonal sides, where the padded box's corner
   * reaches into the square drawn around a round mark. */
  ownObstacle?: GraphRect;
}

export interface PlacedGraphLabel {
  key: string;
  /** The request's anchor, graph units: the canvas draws the box relative to it. */
  anchor: GraphPoint;
  side: GraphLabelSide;
  lines: string[];
  wrapped: boolean;
  /** Box relative to the anchor, local units. */
  left: number;
  top: number;
  width: number;
  lineHeight: number;
}

/** What a title used last time, tried first so titles stay put while they still fit. */
export interface GraphLabelPreviousPlacement {
  side: GraphLabelSide;
  wrapped: boolean;
}

export interface GraphLabelPlacementOptions {
  /** Graph-space area titles must stay inside (visible map minus floating tools). */
  bounds: GraphRect;
  /** Graph units per local unit (the canvas's markScale). */
  unitsPerLocal: number;
  /** Node marks, graph units. */
  obstacles: readonly GraphRect[];
  /** Local units kept clear around each title box. */
  paddingLocal: number;
  /** Width of one line of text, local units. */
  measureText: (text: string, font: GraphLabelFont) => number;
  lineHeight: (font: GraphLabelFont) => number;
  previous?: ReadonlyMap<string, GraphLabelPreviousPlacement>;
}

/** Diagonal sides sit this share of the clearance out on each axis: corner gaps read as larger. */
const DIAGONAL_CLEARANCE_SHARE = 0.75;
/** Shortest truncated title worth showing, in characters before the ellipsis. */
const MIN_TRUNCATED_CHARACTERS = 3;
/** Spatial index cell, in label-local units (about one short title wide). */
const INDEX_CELL_LOCAL_UNITS = 64;
const ELLIPSIS = '…';

interface LabelShape {
  lines: string[];
  wrapped: boolean;
  width: number;
  height: number;
  lineHeight: number;
}

/** Uniform grid of boxes: collision checks touch only nearby titles, not every placed one. */
class BoxIndex {
  private readonly cells = new Map<string, GraphRect[]>();
  private readonly cellSize: number;

  constructor(cellSize: number) {
    this.cellSize = cellSize;
  }

  private cellRange(rect: GraphRect) {
    return {
      x0: Math.floor(rect.left / this.cellSize),
      x1: Math.floor(rect.right / this.cellSize),
      y0: Math.floor(rect.top / this.cellSize),
      y1: Math.floor(rect.bottom / this.cellSize),
    };
  }

  insert(rect: GraphRect) {
    const { x0, x1, y0, y1 } = this.cellRange(rect);
    for (let x = x0; x <= x1; x += 1) {
      for (let y = y0; y <= y1; y += 1) {
        const key = `${x}:${y}`;
        const cell = this.cells.get(key);
        if (cell) cell.push(rect);
        else this.cells.set(key, [rect]);
      }
    }
  }

  intersects(rect: GraphRect, ignored?: GraphRect): boolean {
    const { x0, x1, y0, y1 } = this.cellRange(rect);
    for (let x = x0; x <= x1; x += 1) {
      for (let y = y0; y <= y1; y += 1) {
        const cell = this.cells.get(`${x}:${y}`);
        if (cell?.some((other) => other !== ignored && rectsOverlap(rect, other))) return true;
      }
    }
    return false;
  }
}

function rectsOverlap(a: GraphRect, b: GraphRect): boolean {
  return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
}

function rectInside(inner: GraphRect, outer: GraphRect): boolean {
  return inner.left >= outer.left && inner.right <= outer.right
    && inner.top >= outer.top && inner.bottom <= outer.bottom;
}

/** Two lines split at the space nearest the middle, or null for a single word. */
export function wrapTitleInTwo(text: string): [string, string] | null {
  const middle = text.length / 2;
  let best = -1;
  for (let index = text.indexOf(' '); index !== -1; index = text.indexOf(' ', index + 1)) {
    if (best === -1 || Math.abs(index - middle) < Math.abs(best - middle)) best = index;
  }
  if (best <= 0 || best >= text.length - 1) return null;
  return [text.slice(0, best).trimEnd(), text.slice(best + 1).trimStart()];
}

/** The label box's top-left relative to the anchor, local units. */
export function sideOffset(side: GraphLabelSide, width: number, height: number, clearance: number) {
  const diagonal = clearance * DIAGONAL_CLEARANCE_SHARE;
  switch (side) {
    case 'right': return { left: clearance, top: -height / 2 };
    case 'left': return { left: -width - clearance, top: -height / 2 };
    case 'above': return { left: -width / 2, top: -height - clearance };
    case 'below': return { left: -width / 2, top: clearance };
    case 'above-right': return { left: diagonal, top: -height - diagonal };
    case 'above-left': return { left: -width - diagonal, top: -height - diagonal };
    case 'below-right': return { left: diagonal, top: diagonal };
    case 'below-left': return { left: -width - diagonal, top: diagonal };
  }
}

export function placeGraphLabels(
  requests: readonly GraphLabelRequest[],
  options: GraphLabelPlacementOptions,
): PlacedGraphLabel[] {
  const { bounds, unitsPerLocal, paddingLocal, measureText, lineHeight, previous } = options;
  const index = new BoxIndex(INDEX_CELL_LOCAL_UNITS * unitsPerLocal);
  for (const obstacle of options.obstacles) index.insert(obstacle);
  const padding = paddingLocal * unitsPerLocal;

  const shapeOf = (lines: string[], font: GraphLabelFont, wrapped: boolean): LabelShape => {
    const height = lineHeight(font);
    return {
      lines,
      wrapped,
      width: Math.max(...lines.map((line) => measureText(line, font))),
      height: height * lines.length,
      lineHeight: height,
    };
  };

  /** The padded graph-space box for a shape on a side, and the placed label it would become. */
  const candidate = (request: GraphLabelRequest, shape: LabelShape, side: GraphLabelSide) => {
    const offset = sideOffset(side, shape.width, shape.height, request.clearance);
    const box: GraphRect = {
      left: request.anchor.x + (offset.left - paddingLocal) * unitsPerLocal,
      top: request.anchor.y + (offset.top - paddingLocal) * unitsPerLocal,
      right: request.anchor.x + (offset.left + shape.width) * unitsPerLocal + padding,
      bottom: request.anchor.y + (offset.top + shape.height) * unitsPerLocal + padding,
    };
    const label: PlacedGraphLabel = {
      key: request.key, anchor: request.anchor, side, lines: shape.lines, wrapped: shape.wrapped,
      left: offset.left, top: offset.top, width: shape.width, lineHeight: shape.lineHeight,
    };
    return { box, label };
  };

  const tryShape = (request: GraphLabelRequest, shape: LabelShape, sides: readonly GraphLabelSide[]) => {
    for (const side of sides) {
      const { box, label } = candidate(request, shape, side);
      if (rectInside(box, bounds) && !index.intersects(box, request.ownObstacle)) {
        index.insert(box);
        return label;
      }
    }
    return null;
  };

  const placed: PlacedGraphLabel[] = [];
  for (const request of requests) {
    const single = shapeOf([request.text], request.font, false);
    const split = request.canWrap ? wrapTitleInTwo(request.text) : null;
    const wrapped = split ? shapeOf(split, request.font, true) : null;
    const shapes = [single, ...(wrapped ? [wrapped] : [])];

    const remembered = previous?.get(request.key);
    const rememberedShape = remembered && (remembered.wrapped ? wrapped : single);
    let label = rememberedShape ? tryShape(request, rememberedShape, [remembered.side]) : null;
    for (const shape of shapes) {
      if (label) break;
      label = tryShape(request, shape, request.sides);
    }
    if (!label && request.canTruncate) label = placeTruncated(request, shapeOf, tryShape);
    if (!label && request.force && request.sides.length > 0) {
      label = candidate(request, single, request.sides[0]).label;
    }
    if (label) placed.push(label);
  }
  return placed;
}

function placeTruncated(
  request: GraphLabelRequest,
  shapeOf: (lines: string[], font: GraphLabelFont, wrapped: boolean) => LabelShape,
  tryShape: (request: GraphLabelRequest, shape: LabelShape, sides: readonly GraphLabelSide[]) => PlacedGraphLabel | null,
): PlacedGraphLabel | null {
  for (let length = request.text.length - 1; length >= MIN_TRUNCATED_CHARACTERS; length -= 1) {
    const shortened = `${request.text.slice(0, length).trimEnd()}${ELLIPSIS}`;
    const label = tryShape(request, shapeOf([shortened], request.font, false), request.sides);
    if (label) return label;
  }
  return null;
}
