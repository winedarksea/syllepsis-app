// Which titles the graph shows and where: builds placement requests in priority order and keeps
// each title's last side so labels hold still across re-renders. The caller passes the camera to
// place for; during a drag it keeps passing the drag's starting camera, so titles ride along with
// their notes instead of hopping sides mid-drag, and are rechecked when it ends. The mark scale is
// always the rendered one, so placed boxes match the drawn titles and node marks.

import { useEffect, useMemo, useRef } from 'react';
import type { GraphTitleMode } from '../../lib/store';
import type { GraphCluster, GraphAnalysisNode } from '../../types';
import type { GraphCamera, GraphPoint } from '../graphGeometry';
import {
  placeGraphLabels, type GraphLabelPreviousPlacement, type GraphLabelRequest, type GraphLabelSide,
  type PlacedGraphLabel,
} from './graphLabelPlacement';
import type { GraphLabelMetrics } from './graphLabelMeasure';
import { graphNodeTitle } from './graphSelection';
import { visibleGraphRect, type GraphRect, type ScreenInsets, type ScreenSize } from './graphViewport';
import {
  GRAPH_LABEL_PADDING_LOCAL, GRAPH_NODE_LABEL_GAP_LOCAL, clusterRegionReach, graphNodeMarkRadius,
} from './graphMarks';


/** Local units between a cluster's region edge and its name. */
const CLUSTER_LABEL_CLEARANCE_LOCAL = 3;
const CLUSTER_LABEL_SIDES: readonly GraphLabelSide[] = ['above', 'above-right', 'above-left', 'below'];
const VERTICAL_AND_DIAGONAL_SIDES: readonly GraphLabelSide[] = [
  'above', 'below', 'above-right', 'above-left', 'below-right', 'below-left',
];

export interface GraphLabelLayoutInput {
  nodes: readonly GraphAnalysisNode[];
  clusters: readonly GraphCluster[];
  pointsById: ReadonlyMap<string, GraphPoint>;
  nodesByCluster: ReadonlyMap<number, readonly GraphAnalysisNode[]>;
  selectedNodeId: string | null;
  selectedClusterId: number | null;
  hoveredNodeId: string | null;
  titleMode: GraphTitleMode;
  camera: GraphCamera;
  /** The rendered mark scale (graphMarkScale of the live camera), not the placement camera's. */
  markScale: number;
  size: ScreenSize | null;
  insets: ScreenInsets;
  metrics: GraphLabelMetrics | null;
}

/** Titles by key: `node:<id>` and `cluster:<id>`. */
export type GraphLabelLayout = ReadonlyMap<string, PlacedGraphLabel>;

export const nodeLabelKey = (id: string) => `node:${id}`;
export const clusterLabelKey = (id: number) => `cluster:${id}`;

/** Outward first: a note left of centre tries its left side before its right, and vice versa. */
function noteSides(point: GraphPoint, bounds: GraphRect): readonly GraphLabelSide[] {
  const leftOfCentre = point.x < (bounds.left + bounds.right) / 2;
  return [leftOfCentre ? 'left' : 'right', leftOfCentre ? 'right' : 'left', ...VERTICAL_AND_DIAGONAL_SIDES];
}

function pointInside(point: GraphPoint, rect: GraphRect): boolean {
  return point.x >= rect.left && point.x <= rect.right && point.y >= rect.top && point.y <= rect.bottom;
}

/** Where a cluster's name sits: centred over its members, just above the drawn region. */
function clusterLabelAnchor(points: readonly GraphPoint[]): GraphPoint {
  return {
    x: points.reduce((sum, point) => sum + point.x, 0) / points.length,
    y: Math.min(...points.map((point) => point.y)) - clusterRegionReach(points.length),
  };
}

export function buildGraphLabelRequests(input: GraphLabelLayoutInput, bounds: GraphRect): {
  requests: GraphLabelRequest[];
  obstacles: GraphRect[];
} {
  const { nodes, pointsById, selectedNodeId, hoveredNodeId, markScale } = input;
  const obstacles: GraphRect[] = [];
  const obstacleByNodeId = new Map<string, GraphRect>();
  const nodeById = new Map(nodes.map((node) => [node.id, node]));
  // Sized by selection only: hover enlarges a mark by less than the label padding, and letting it
  // grow the obstacle would shuffle neighbouring titles every time the pointer crosses a note.
  const radiusOf = (node: GraphAnalysisNode) => {
    const selected = node.id === selectedNodeId;
    return graphNodeMarkRadius(node, { selected, active: selected });
  };
  for (const node of nodes) {
    const point = pointsById.get(node.id);
    if (!point) continue;
    const reach = radiusOf(node) * markScale;
    const obstacle = { left: point.x - reach, top: point.y - reach, right: point.x + reach, bottom: point.y + reach };
    obstacles.push(obstacle);
    obstacleByNodeId.set(node.id, obstacle);
  }

  const noteRequest = (node: GraphAnalysisNode, emphasized: boolean, force = false): GraphLabelRequest | null => {
    const point = pointsById.get(node.id);
    if (!point || !pointInside(point, bounds)) return null;
    return {
      key: nodeLabelKey(node.id),
      anchor: point,
      text: graphNodeTitle(node),
      font: emphasized ? 'note-strong' : 'note',
      clearance: radiusOf(node) + GRAPH_NODE_LABEL_GAP_LOCAL,
      sides: noteSides(point, bounds),
      canWrap: true,
      canTruncate: emphasized,
      force,
      ownObstacle: obstacleByNodeId.get(node.id),
    };
  };

  const requests: GraphLabelRequest[] = [];
  const selectedNode = selectedNodeId ? nodeById.get(selectedNodeId) : undefined;
  if (selectedNode) {
    const request = noteRequest(selectedNode, true);
    if (request) requests.push(request);
  }

  const focusClusterId = input.selectedClusterId ?? selectedNode?.cluster_id ?? null;
  const clustersByPriority = [...input.clusters].sort((a, b) =>
    Number(b.id === focusClusterId) - Number(a.id === focusClusterId) || b.node_count - a.node_count);
  for (const cluster of clustersByPriority) {
    const points = (input.nodesByCluster.get(cluster.id) ?? [])
      .map((node) => pointsById.get(node.id))
      .filter((point): point is GraphPoint => point !== undefined);
    if (points.length === 0) continue;
    requests.push({
      key: clusterLabelKey(cluster.id),
      anchor: clusterLabelAnchor(points),
      text: cluster.label,
      font: 'cluster',
      clearance: CLUSTER_LABEL_CLEARANCE_LOCAL,
      sides: CLUSTER_LABEL_SIDES,
      canWrap: true,
      canTruncate: false,
    });
  }

  // Hover forces a title, which is drawn without claiming space, so pointing moves nobody else's.
  const hoveredNode = hoveredNodeId && hoveredNodeId !== selectedNodeId ? nodeById.get(hoveredNodeId) : undefined;
  if (input.titleMode === 'auto') {
    const others = nodes
      .filter((node) => node.id !== selectedNodeId)
      .sort((a, b) =>
        Number(b.cluster_id != null && b.cluster_id === focusClusterId)
          - Number(a.cluster_id != null && a.cluster_id === focusClusterId)
        || Number(b.starred) - Number(a.starred));
    for (const node of others) {
      const request = noteRequest(node, false, node === hoveredNode);
      if (request) requests.push(request);
    }
  } else if (hoveredNode) {
    const request = noteRequest(hoveredNode, false, true);
    if (request) requests.push(request);
  }
  return { requests, obstacles };
}

export function useGraphLabelLayout(input: GraphLabelLayoutInput): GraphLabelLayout {
  const previousRef = useRef<ReadonlyMap<string, GraphLabelPreviousPlacement>>(new Map());
  const {
    nodes, clusters, pointsById, nodesByCluster, selectedNodeId, selectedClusterId, hoveredNodeId,
    titleMode, camera, markScale, size, insets, metrics,
  } = input;
  const layout = useMemo<GraphLabelLayout>(() => {
    if (!size || size.width <= 0 || size.height <= 0 || !metrics) return new Map();
    const bounds = visibleGraphRect(camera, size, insets);
    const { requests, obstacles } = buildGraphLabelRequests({
      nodes, clusters, pointsById, nodesByCluster, selectedNodeId, selectedClusterId, hoveredNodeId,
      titleMode, camera, markScale, size, insets, metrics,
    }, bounds);
    const placed = placeGraphLabels(requests, {
      bounds,
      unitsPerLocal: markScale,
      obstacles,
      paddingLocal: GRAPH_LABEL_PADDING_LOCAL,
      measureText: metrics.measureText,
      lineHeight: metrics.lineHeight,
      previous: previousRef.current,
    });
    return new Map(placed.map((label) => [label.key, label]));
  }, [
    nodes, clusters, pointsById, nodesByCluster, selectedNodeId, selectedClusterId, hoveredNodeId,
    titleMode, camera, markScale, size, insets, metrics,
  ]);
  useEffect(() => {
    previousRef.current = new Map([...layout].map(([key, label]) => [key, { side: label.side, wrapped: label.wrapped }]));
  }, [layout]);
  return layout;
}
