// Cluster regions (the tinted hulls, discs and pair bands under everything else) and cluster
// names. Memoized: during a pan only the SVG's viewBox changes, and that alone moves them.

import { memo } from 'react';
import type { GraphAnalysisNode, GraphCluster } from '../../types';
import { graphNodePoint, paddedHullPath } from '../graphGeometry';
import { GraphLabelText } from './GraphLabelText';
import {
  GRAPH_CLUSTER_HULL_PADDING, GRAPH_CLUSTER_PAIR_STROKE_WIDTH, GRAPH_CLUSTER_SINGLE_RADIUS,
} from './graphMarks';
import { clusterLabelKey, type GraphLabelLayout } from './useGraphLabelLayout';

/** Five tints and three outline patterns, cycled, so neighbouring clusters tell apart. */
const CLUSTER_TINT_COUNT = 5;
const CLUSTER_PATTERN_COUNT = 3;

function graphClusterClassName(clusterId: number): string {
  return `gv-cluster-${clusterId % CLUSTER_TINT_COUNT} gv-pattern-${clusterId % CLUSTER_PATTERN_COUNT}`;
}

interface ClusterEmphasis {
  selectedClusterId: number | null;
  /** Notes near the selection (graphNodeIdsNearSelection); null with nothing selected. */
  nearSelection: ReadonlySet<string> | null;
}

function emphasisSuffix(clusterId: number, { selectedClusterId, nearSelection }: ClusterEmphasis, block: string) {
  if (selectedClusterId === clusterId) return ` ${block}--selected`;
  return nearSelection !== null ? ` ${block}--distant` : '';
}

interface GraphClusterRegionsProps extends ClusterEmphasis {
  clusters: readonly GraphCluster[];
  nodesByCluster: ReadonlyMap<number, readonly GraphAnalysisNode[]>;
}

export const GraphClusterRegions = memo(function GraphClusterRegions({
  clusters, nodesByCluster, selectedClusterId, nearSelection,
}: GraphClusterRegionsProps) {
  const emphasis = { selectedClusterId, nearSelection };
  return (
    <g className="gv-cluster-regions">
      {clusters.map((cluster) => {
        const points = (nodesByCluster.get(cluster.id) ?? []).map(graphNodePoint);
        if (points.length === 0) return null;
        return (
          <g
            key={cluster.id}
            className={`gv-cluster-region ${graphClusterClassName(cluster.id)}${emphasisSuffix(cluster.id, emphasis, 'gv-cluster-region')}`}
          >
            {points.length === 1 ? (
              <circle cx={points[0].x} cy={points[0].y} r={GRAPH_CLUSTER_SINGLE_RADIUS} />
            ) : points.length === 2 ? (
              <line
                x1={points[0].x} y1={points[0].y} x2={points[1].x} y2={points[1].y}
                strokeWidth={GRAPH_CLUSTER_PAIR_STROKE_WIDTH}
              />
            ) : (
              <path d={paddedHullPath(points, GRAPH_CLUSTER_HULL_PADDING)} />
            )}
          </g>
        );
      })}
    </g>
  );
});

interface GraphClusterLabelsProps extends ClusterEmphasis {
  clusters: readonly GraphCluster[];
  labels: GraphLabelLayout;
  markScale: number;
}

export const GraphClusterLabels = memo(function GraphClusterLabels({
  clusters, labels, markScale, selectedClusterId, nearSelection,
}: GraphClusterLabelsProps) {
  const emphasis = { selectedClusterId, nearSelection };
  return (
    <g className="gv-cluster-labels">
      {clusters.map((cluster) => {
        const label = labels.get(clusterLabelKey(cluster.id));
        if (!label) return null;
        return (
          <g
            key={cluster.id}
            transform={`translate(${label.anchor.x} ${label.anchor.y}) scale(${markScale})`}
            className={`gv-cluster-label-group ${graphClusterClassName(cluster.id)}${emphasisSuffix(cluster.id, emphasis, 'gv-cluster-label-group')}`}
          >
            <GraphLabelText label={label} className="gv-cluster-label" />
          </g>
        );
      })}
    </g>
  );
});
