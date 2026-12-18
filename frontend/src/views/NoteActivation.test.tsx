import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { GraphCanvas } from './GraphCanvas';
import { TimelineCanvas } from './TimelineCanvas';
import type { GraphAnalysisResult } from '../types';

const graphSvgRect = {
  x: 0,
  y: 0,
  left: 0,
  top: 0,
  right: 1200,
  bottom: 720,
  width: 1200,
  height: 720,
  toJSON: () => ({}),
} as DOMRect;

beforeEach(() => {
  Object.defineProperty(SVGElement.prototype, 'getBoundingClientRect', {
    configurable: true,
    value() {
      return graphSvgRect;
    },
  });
  Object.defineProperty(SVGElement.prototype, 'getScreenCTM', {
    configurable: true,
    value() {
      return svgMatrix(1, 100, 0);
    },
  });
  Object.defineProperty(SVGElement.prototype, 'createSVGPoint', {
    configurable: true,
    value: () => ({
      x: 0,
      y: 0,
      matrixTransform(this: { x: number; y: number }, matrix: { a: number; d: number; e: number; f: number }) {
        return {
          x: this.x * matrix.a + matrix.e,
          y: this.y * matrix.d + matrix.f,
        };
      },
    }),
  });
  Object.defineProperty(SVGElement.prototype, 'setPointerCapture', {
    configurable: true,
    value: vi.fn(),
  });
  Object.defineProperty(SVGElement.prototype, 'releasePointerCapture', {
    configurable: true,
    value: vi.fn(),
  });
  Object.defineProperty(SVGElement.prototype, 'hasPointerCapture', {
    configurable: true,
    value: () => true,
  });
});

afterEach(() => {
  cleanup();
});

describe('note activation in SVG views', () => {
  it('selects graph nodes on pointer click instead of opening them', () => {
    const onSelectNode = vi.fn();
    const { container } = render(
      <GraphCanvas
        result={graphResult()}
        semanticEdges={[]}
        titleMode="selected"
        loading={false}
        onSelectNode={onSelectNode}
      />,
    );
    const svg = container.querySelector<SVGSVGElement>('svg.gv-svg')!;

    fireEvent.pointerDown(svg, { pointerId: 1, clientX: 600, clientY: 360 });
    fireEvent.pointerUp(svg, { pointerId: 1, clientX: 600, clientY: 360 });

    expect(onSelectNode).toHaveBeenCalledWith('note-1');
  });

  it('selects graph nodes when the SVG drawing is letterboxed', () => {
    const onSelectNode = vi.fn();
    const { container } = render(
      <GraphCanvas
        result={graphResult({ x: 0, y: 0.5 })}
        semanticEdges={[]}
        titleMode="selected"
        loading={false}
        onSelectNode={onSelectNode}
      />,
    );
    const svg = container.querySelector<SVGSVGElement>('svg.gv-svg')!;

    fireEvent.pointerDown(svg, { pointerId: 1, clientX: 170, clientY: 360 });
    fireEvent.pointerUp(svg, { pointerId: 1, clientX: 170, clientY: 360 });

    expect(onSelectNode).toHaveBeenCalledWith('note-1');
  });

  it('opens timeline nodes on pointer click', () => {
    const onOpenNote = vi.fn();
    const { container } = render(
      <TimelineCanvas
        result={graphResult({ mode: 'timeline', includeTimeline: true })}
        showAllTitles={false}
        showPriorRelationships={false}
        colorBy="category"
        loading={false}
        onOpenNote={onOpenNote}
      />,
    );
    const svg = container.querySelector<SVGSVGElement>('svg.gv-svg')!;

    fireEvent.pointerDown(svg, { pointerId: 1, clientX: 600, clientY: 319 });
    fireEvent.pointerUp(svg, { pointerId: 1, clientX: 600, clientY: 319 });

    expect(onOpenNote).toHaveBeenCalledWith('note-1');
  });
});

function graphResult(overrides: {
  mode?: GraphAnalysisResult['mode'];
  includeTimeline?: boolean;
  x?: number;
  y?: number;
} = {}): GraphAnalysisResult {
  return {
    mode: overrides.mode ?? 'categories',
    nodes: [{
      id: 'note-1',
      type: 'note',
      title: 'Note one',
      cluster_id: null,
      summary: '',
      body_first_line: '',
      categories: [],
      classification: 'note',
      priority: 'standard',
      starred: false,
      created: '2024-01-01T00:00:00Z',
      updated: '2024-01-02T00:00:00Z',
      x: overrides.x ?? 0.5,
      y: overrides.y ?? 0.5,
      outlier: false,
      no_semantic_signal: false,
      timeline_date: overrides.includeTimeline
        ? { at_ms: 1_700_000_000_000, source_field: 'created', used_fallback: false, date_only: false }
        : undefined,
    }],
    clusters: [],
    semantic_edges: [],
    prior_edges: [],
    link_edges: [],
    provider: { id: 'test', semantic: false },
    summary: {
      note_count: 1,
      embedded_note_count: 0,
      cluster_count: 0,
      outlier_count: 0,
      no_signal_count: 0,
      semantic_edge_candidate_count: 0,
    },
    timeline: overrides.includeTimeline
      ? {
        start_ms: 1_700_000_000_000,
        end_ms: 1_700_000_000_000,
        focus_start_x: 0,
        focus_end_x: 1,
        granularity: 'auto',
        ticks: [],
        undated_count: 0,
        bucket_count: 1,
      }
      : undefined,
  };
}

function svgMatrix(scale: number, translateX: number, translateY: number) {
  return {
    a: scale,
    d: scale,
    e: translateX,
    f: translateY,
    inverse() {
      return svgMatrix(1 / scale, -translateX / scale, -translateY / scale);
    },
  };
}
