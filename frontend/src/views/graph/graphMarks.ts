// Sizes of the marks GraphCanvas draws, in label-local units (scaled by markScale on screen). Title
// placement treats these as obstacles, so the drawing and the placement read the same numbers.

import type { GraphAnalysisNode } from '../../types';

export const GRAPH_NODE_RADIUS_LOCAL = 6;
export const GRAPH_NODE_ACTIVE_RADIUS_LOCAL = 8;
export const GRAPH_OUTLIER_RING_RADIUS_LOCAL = 12;
export const GRAPH_NO_SIGNAL_RING_RADIUS_LOCAL = 11;
/** Pale disc behind the selected note; faint enough that a title may touch it. */
export const GRAPH_SELECTED_HALO_RADIUS_LOCAL = 12;

/** Gap between a mark's edge and its title. */
export const GRAPH_NODE_LABEL_GAP_LOCAL = 6;
/** Kept clear around every title box (the reviewer's 3 px). */
export const GRAPH_LABEL_PADDING_LOCAL = 3;

/** Cluster regions, graph units: a lone member's disc, a pair's stroked line, a hull's padding. */
export const GRAPH_CLUSTER_SINGLE_RADIUS = 38;
export const GRAPH_CLUSTER_PAIR_STROKE_WIDTH = 72;
export const GRAPH_CLUSTER_HULL_PADDING = 30;

/** How far a cluster's drawn region reaches beyond its topmost member, graph units. */
export function clusterRegionReach(memberCount: number): number {
  if (memberCount === 1) return GRAPH_CLUSTER_SINGLE_RADIUS;
  if (memberCount === 2) return GRAPH_CLUSTER_PAIR_STROKE_WIDTH / 2;
  return GRAPH_CLUSTER_HULL_PADDING;
}

/** The outermost drawn ring of a node: its shape, or the outlier / no-signal ring around it. */
export function graphNodeMarkRadius(node: GraphAnalysisNode, state: { active: boolean; selected: boolean }): number {
  const shape = state.active || state.selected ? GRAPH_NODE_ACTIVE_RADIUS_LOCAL : GRAPH_NODE_RADIUS_LOCAL;
  const outlierRing = node.outlier ? GRAPH_OUTLIER_RING_RADIUS_LOCAL : 0;
  const noSignalRing = node.no_semantic_signal ? GRAPH_NO_SIGNAL_RING_RADIUS_LOCAL : 0;
  return Math.max(shape, outlierRing, noSignalRing);
}
