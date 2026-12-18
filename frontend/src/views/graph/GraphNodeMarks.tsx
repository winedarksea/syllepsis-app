// The notes on the Graph: a mark per note in the theme's shape, its status rings and its placed
// title. Memoized: during a pan only the SVG's viewBox changes, and that alone moves them; titles
// hold their placement for the drag (useGraphLabelLayout), so nothing here re-renders.

import { memo } from 'react';
import type { GraphAnalysisNode } from '../../types';
import type { GraphPoint } from '../graphGeometry';
import { GraphLabelText } from './GraphLabelText';
import {
  GRAPH_NODE_ACTIVE_RADIUS_LOCAL, GRAPH_NODE_RADIUS_LOCAL, GRAPH_NO_SIGNAL_RING_RADIUS_LOCAL,
  GRAPH_OUTLIER_RING_RADIUS_LOCAL, GRAPH_SELECTED_HALO_RADIUS_LOCAL,
} from './graphMarks';
import { nodeLabelKey, type GraphLabelLayout } from './useGraphLabelLayout';

/** Node outline colours cycle with the cluster tints (GraphCanvas.css). */
const NODE_TINT_COUNT = 5;
/** How far a star's inner corners sit towards the centre, as a share of its radius. */
const STAR_INNER_RADIUS_SHARE = 0.42;
const HEX_CORNER_COUNT = 6;

interface GraphNodeMarksProps {
  nodes: readonly GraphAnalysisNode[];
  pointsById: ReadonlyMap<string, GraphPoint>;
  labels: GraphLabelLayout;
  markScale: number;
  /** The theme's node shape: 'star', 'hex' or a circle. */
  graphNode: string;
  selectedNodeId: string | null;
  selectedClusterMemberIds: ReadonlySet<string>;
  hoveredNodeId: string | null;
  /** Notes near the selection (graphNodeIdsNearSelection); null with nothing selected. */
  nearSelection: ReadonlySet<string> | null;
  /** A stable setter: a new function each render would undo the memo. */
  onHoverNode: (update: (current: string | null) => string | null) => void;
}

export const GraphNodeMarks = memo(function GraphNodeMarks({
  nodes, pointsById, labels, markScale, graphNode, selectedNodeId, selectedClusterMemberIds,
  hoveredNodeId, nearSelection, onHoverNode,
}: GraphNodeMarksProps) {
  return (
    <g className="gv-nodes">
      {nodes.map((node) => {
        const point = pointsById.get(node.id)!;
        const selected = selectedNodeId === node.id;
        const active = hoveredNodeId === node.id || selected;
        const inSelectedCluster = selectedClusterMemberIds.has(node.id);
        const label = labels.get(nodeLabelKey(node.id));
        const clusterClass = node.cluster_id == null ? '' : ` gv-node--${node.cluster_id % NODE_TINT_COUNT}`;
        const stateClasses = `${active ? ' gv-node-active' : ''}${selected ? ' gv-node-selected' : ''}${inSelectedCluster ? ' gv-node-in-selection' : ''}${nearSelection && !active && !nearSelection.has(node.id) ? ' gv-node--distant' : ''}`;
        return (
          <g
            key={node.id}
            transform={`translate(${point.x} ${point.y}) scale(${markScale})`}
            className={`gv-node${clusterClass}${stateClasses}${node.outlier ? ' gv-node-outlier' : ''}${node.no_semantic_signal ? ' gv-node-no-signal' : ''}`}
            onMouseEnter={() => onHoverNode(() => node.id)}
            onMouseLeave={() => onHoverNode((current) => (current === node.id ? null : current))}
          >
            {selected && <circle r={GRAPH_SELECTED_HALO_RADIUS_LOCAL} className="gv-node-halo" />}
            <NodeShape graphNode={graphNode} active={active} />
            {node.outlier && <circle r={GRAPH_OUTLIER_RING_RADIUS_LOCAL} className="gv-node-status-ring" />}
            {node.no_semantic_signal && <circle r={GRAPH_NO_SIGNAL_RING_RADIUS_LOCAL} className="gv-node-status-ring" />}
            {label && (
              <GraphLabelText label={label} className={selected ? 'gv-node-label gv-node-label--strong' : 'gv-node-label'} />
            )}
          </g>
        );
      })}
    </g>
  );
});

function NodeShape({ graphNode, active }: { graphNode: string; active: boolean }) {
  const radius = active ? GRAPH_NODE_ACTIVE_RADIUS_LOCAL : GRAPH_NODE_RADIUS_LOCAL;
  if (graphNode === 'star') {
    const inset = radius * STAR_INNER_RADIUS_SHARE;
    const path = `M0,${-radius} L${inset},${-inset} L${radius},0 L${inset},${inset} L0,${radius} L${-inset},${inset} L${-radius},0 L${-inset},${-inset} Z`;
    return <path d={path} className="gv-node-dot" />;
  }
  if (graphNode === 'hex') {
    const points = Array.from({ length: HEX_CORNER_COUNT }, (_, index) => {
      const angle = (2 * Math.PI / HEX_CORNER_COUNT) * index;
      return `${(radius * Math.cos(angle)).toFixed(2)},${(radius * Math.sin(angle)).toFixed(2)}`;
    }).join(' ');
    return <polygon points={points} className="gv-node-dot" />;
  }
  return <circle r={radius} className="gv-node-dot" />;
}
