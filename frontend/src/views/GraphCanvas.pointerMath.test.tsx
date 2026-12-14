import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { GraphCanvas } from './GraphCanvas';
import { TimelineCanvas } from './TimelineCanvas';
import type { GraphScreenPoint } from './graphInteraction';
import { graphTestNode, twoClusterGraphResult } from './graph/graphTestFixtures';
import {
  applyMatrix, installMeetFitSvgLayout, meetFitScreenMatrix, parseViewBox, PHONE_GRAPH_CANVAS_RECT,
} from './graph/svgMeetFitTestStubs';
import type { GraphAnalysisResult, GraphTimelineNodeDate } from '../types';
import { GRAPH_HEIGHT, GRAPH_WIDTH } from './graphGeometry';

const PAN_DISTANCE_PX = 100;
const PIXEL_TOLERANCE_DIGITS = 6;
const ANCHOR_NODE_INDEX = 0;
const REFERENCE_NODE_INDEX = 1;

beforeEach(() => {
  installMeetFitSvgLayout(PHONE_GRAPH_CANVAS_RECT);
});

afterEach(() => {
  cleanup();
});

// A node's on-screen position: its user-space translate through the svg's current meet-fit CTM.
function nodeClientPoint(container: HTMLElement, nodeIndex = ANCHOR_NODE_INDEX): GraphScreenPoint {
  const svg = container.querySelector('svg')!;
  const transform = container.querySelectorAll('.gv-nodes .gv-node')[nodeIndex].getAttribute('transform')!;
  const [, x, y] = /translate\(([-\d.e]+) ([-\d.e]+)\)/.exec(transform)!;
  const matrix = meetFitScreenMatrix(parseViewBox(svg.getAttribute('viewBox')), PHONE_GRAPH_CANVAS_RECT);
  return applyMatrix(matrix, { x: Number(x), y: Number(y) });
}

function pan(svg: SVGSVGElement, from: GraphScreenPoint, to: GraphScreenPoint) {
  fireEvent.pointerDown(svg, { pointerId: 1, clientX: from.x, clientY: from.y });
  fireEvent.pointerMove(svg, { pointerId: 1, clientX: to.x, clientY: to.y });
  fireEvent.pointerUp(svg, { pointerId: 1, clientX: to.x, clientY: to.y });
}

// One pinch step with its midpoint on `anchor`: the first finger stays, the second spreads out.
function pinchOpenAround(svg: SVGSVGElement, anchor: GraphScreenPoint) {
  fireEvent.pointerDown(svg, { pointerId: 1, clientX: anchor.x - 40, clientY: anchor.y - 30 });
  fireEvent.pointerDown(svg, { pointerId: 2, clientX: anchor.x + 10, clientY: anchor.y - 10 });
  fireEvent.pointerMove(svg, { pointerId: 2, clientX: anchor.x + 40, clientY: anchor.y + 30 });
  fireEvent.pointerUp(svg, { pointerId: 2, clientX: anchor.x + 40, clientY: anchor.y + 30 });
  fireEvent.pointerUp(svg, { pointerId: 1, clientX: anchor.x - 40, clientY: anchor.y - 30 });
}

function offCenterGraphResult(): GraphAnalysisResult {
  return twoClusterGraphResult({
    nodes: [graphTestNode('off-center', { x: 0.2, y: 0.3 }), graphTestNode('reference', { x: 0.6, y: 0.7 })],
    clusters: [],
  });
}

const testTimelineDate: GraphTimelineNodeDate = {
  at_ms: 1_700_000_000_000, source_field: 'created', used_fallback: false, date_only: false,
};

function offCenterTimelineResult(): GraphAnalysisResult {
  return twoClusterGraphResult({
    mode: 'timeline',
    clusters: [],
    nodes: [
      graphTestNode('off-center', { x: 0.2, y: 0.3, timeline_date: testTimelineDate }),
      graphTestNode('reference', { x: 0.6, y: 0.7, timeline_date: testTimelineDate }),
    ],
    timeline: {
      start_ms: 1_700_000_000_000,
      end_ms: 1_700_000_000_000,
      focus_start_x: 0,
      focus_end_x: 1,
      granularity: 'auto',
      ticks: [],
      undated_count: 0,
      bucket_count: 1,
    },
  });
}

function renderGraph() {
  const view = render(
    <GraphCanvas
      result={offCenterGraphResult()}
      semanticEdges={[]}
      showAllTitles={false}
      loading={false}
      onSelectNode={vi.fn()}
    />,
  );
  return { ...view, svg: view.container.querySelector('svg')! };
}

function renderTimeline() {
  const view = render(
    <TimelineCanvas
      result={offCenterTimelineResult()}
      showAllTitles={false}
      showPriorRelationships={false}
      colorBy="category"
      loading={false}
      onOpenNote={vi.fn()}
    />,
  );
  return { ...view, svg: view.container.querySelector('svg')! };
}

describe.each([
  ['graph', renderGraph],
  ['timeline', renderTimeline],
])('%s camera on a letterboxed 384×529 canvas', (_name, renderCanvas) => {
  it('moves a node exactly with a 100 px pan on both axes', () => {
    const { container, svg } = renderCanvas();
    const before = nodeClientPoint(container);

    pan(svg, { x: 150, y: 200 }, { x: 150 + PAN_DISTANCE_PX, y: 200 + PAN_DISTANCE_PX });

    const after = nodeClientPoint(container);
    expect(after.x - before.x).toBeCloseTo(PAN_DISTANCE_PX, PIXEL_TOLERANCE_DIGITS);
    expect(after.y - before.y).toBeCloseTo(PAN_DISTANCE_PX, PIXEL_TOLERANCE_DIGITS);
  });

  it('pans to where the finger lifts when a slow device coalesced the moves away', () => {
    // On the A03s a whole swipe can arrive as pointerdown then pointerup with no move between.
    const { container, svg } = renderCanvas();
    const before = nodeClientPoint(container);

    fireEvent.pointerDown(svg, { pointerId: 1, clientX: 150, clientY: 200 });
    fireEvent.pointerUp(svg, { pointerId: 1, clientX: 150 + PAN_DISTANCE_PX, clientY: 200 + PAN_DISTANCE_PX });

    const after = nodeClientPoint(container);
    expect(after.x - before.x).toBeCloseTo(PAN_DISTANCE_PX, PIXEL_TOLERANCE_DIGITS);
    expect(after.y - before.y).toBeCloseTo(PAN_DISTANCE_PX, PIXEL_TOLERANCE_DIGITS);
  });

  it('keeps the point under an off-center pinch fixed while zooming', () => {
    const { container, svg } = renderCanvas();
    const anchor = nodeClientPoint(container);
    const spreadBefore = nodeClientPoint(container, REFERENCE_NODE_INDEX).x - anchor.x;

    pinchOpenAround(svg, anchor);

    // The view zoomed in: the reference node moved away from the anchor...
    const spreadAfter = nodeClientPoint(container, REFERENCE_NODE_INDEX).x - nodeClientPoint(container).x;
    expect(spreadAfter).toBeGreaterThan(spreadBefore);
    // ...yet the node under the fingers stayed put.
    const after = nodeClientPoint(container);
    expect(after.x).toBeCloseTo(anchor.x, PIXEL_TOLERANCE_DIGITS);
    expect(after.y).toBeCloseTo(anchor.y, PIXEL_TOLERANCE_DIGITS);
  });
});

describe('timeline camera keeps its SVG viewBox fixed', () => {
  it('projects pans in the canvas, so the viewBox stays at the full graph size', () => {
    const { svg } = renderTimeline();
    const fixedViewBox = `0 0 ${GRAPH_WIDTH} ${GRAPH_HEIGHT}`;
    expect(svg.getAttribute('viewBox')).toBe(fixedViewBox);

    pan(svg, { x: 150, y: 200 }, { x: 250, y: 300 });

    expect(svg.getAttribute('viewBox')).toBe(fixedViewBox);
  });
});
