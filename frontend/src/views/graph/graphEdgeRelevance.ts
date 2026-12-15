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
