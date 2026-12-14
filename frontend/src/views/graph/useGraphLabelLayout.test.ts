import { describe, expect, it } from 'vitest';
import { graphNodePoint } from '../graphGeometry';
import { INITIAL_GRAPH_CAMERA } from './graphViewMemory';
import { buildGraphLabelRequests, nodeLabelKey, type GraphLabelLayoutInput } from './useGraphLabelLayout';
import { groupNodesByCluster } from './graphSelection';
import { twoClusterGraphResult } from './graphTestFixtures';
import { NO_SCREEN_INSETS } from './graphViewport';
import { graphNodeMarkRadius } from './graphMarks';

const WHOLE_GRAPH = { left: -10_000, top: -10_000, right: 10_000, bottom: 10_000 };

function layoutInput(overrides: Partial<GraphLabelLayoutInput> = {}): GraphLabelLayoutInput {
  const { nodes, clusters } = twoClusterGraphResult();
  return {
    nodes,
    clusters,
    pointsById: new Map(nodes.map((node) => [node.id, graphNodePoint(node)])),
    nodesByCluster: groupNodesByCluster(nodes),
    selectedNodeId: null,
    selectedClusterId: null,
    hoveredNodeId: null,
    titleMode: 'auto',
    camera: INITIAL_GRAPH_CAMERA,
    markScale: 1,
    size: { width: 1000, height: 720 },
    insets: NO_SCREEN_INSETS,
    metrics: null,
    ...overrides,
  };
}

const requestsFor = (overrides: Partial<GraphLabelLayoutInput>) =>
  buildGraphLabelRequests(layoutInput(overrides), WHOLE_GRAPH).requests;

describe('buildGraphLabelRequests hover', () => {
  it('forces the hovered title in auto mode, keeping its place in the priority order', () => {
    const plain = requestsFor({});
    const hovered = requestsFor({ hoveredNodeId: 'method-b' });
    expect(hovered.map((request) => request.key)).toEqual(plain.map((request) => request.key));
    const hoveredRequests = hovered.filter((request) => request.key === nodeLabelKey('method-b'));
    expect(hoveredRequests).toHaveLength(1);
    expect(hoveredRequests[0].force).toBe(true);
    expect(hovered.filter((request) => request.force)).toHaveLength(1);
  });

  it('adds a forced hovered title in selected-only mode', () => {
    const requests = requestsFor({ titleMode: 'selected', selectedNodeId: 'trial-1', hoveredNodeId: 'method-b' });
    const last = requests[requests.length - 1];
    expect(last.key).toBe(nodeLabelKey('method-b'));
    expect(last.force).toBe(true);
  });

  it('keeps every obstacle the same size when the pointer moves onto a note', () => {
    const resting = buildGraphLabelRequests(layoutInput(), WHOLE_GRAPH).obstacles;
    const hovering = buildGraphLabelRequests(layoutInput({ hoveredNodeId: 'method-b' }), WHOLE_GRAPH).obstacles;
    expect(hovering).toEqual(resting);
  });

  it('sizes obstacles by the rendered mark scale it is given', () => {
    const { obstacles } = buildGraphLabelRequests(layoutInput({ markScale: 2.5 }), WHOLE_GRAPH);
    const node = layoutInput().nodes[0];
    const reach = graphNodeMarkRadius(node, { selected: false, active: false }) * 2.5;
    expect(obstacles[0].right - obstacles[0].left).toBeCloseTo(reach * 2);
  });
});
