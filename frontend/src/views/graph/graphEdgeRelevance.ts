// What on the map belongs to the selection: the edges that explain it, and the notes near enough to
// it that their titles keep their full strength.

import type { GraphLinkEdge, GraphSemanticEdge } from '../../types';

/** Whether an edge says something about the selection: it touches the selected note, or, with only
 * a cluster selected, it joins two of the cluster's notes. */
export function edgeExplainsSelection(
  edge: { source: string; target: string },
  selectedNodeId: string | null,
  selectedClusterMemberIds: ReadonlySet<string>,
): boolean {
  if (selectedNodeId !== null) return edge.source === selectedNodeId || edge.target === selectedNodeId;
  return selectedClusterMemberIds.has(edge.source) && selectedClusterMemberIds.has(edge.target);
}

/** The selected note or cluster, the notes it links to or is linked from, and, around one selected
 * note, the notes drawn as similar to it. Null with nothing selected: then nothing is far away. */
export function graphNodeIdsNearSelection(
  selection: { nodeId: string | null; clusterMemberIds: ReadonlySet<string> },
  linkEdges: readonly GraphLinkEdge[],
  drawnSemanticEdges: readonly GraphSemanticEdge[],
): ReadonlySet<string> | null {
  const { nodeId, clusterMemberIds } = selection;
  if (nodeId === null && clusterMemberIds.size === 0) return null;
  const near = new Set(clusterMemberIds);
  if (nodeId !== null) near.add(nodeId);
  const isFocus = (id: string) => (nodeId !== null ? id === nodeId : clusterMemberIds.has(id));
  const addNeighbours = (edges: readonly { source: string; target: string }[]) => {
    for (const { source, target } of edges) {
      if (isFocus(source)) near.add(target);
      if (isFocus(target)) near.add(source);
    }
  };
  addNeighbours(linkEdges);
  if (nodeId !== null) addNeighbours(drawnSemanticEdges);
  return near;
}
