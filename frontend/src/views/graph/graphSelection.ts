// What the Graph has selected: a cluster, a note, or a note inside its cluster. The selection is
// stored as the writer made it and resolved against each fresh analysis result, because the
// analysis is recomputed whenever the view mounts (a trip to the editor and Back) and a note may
// have been trashed or a clustering may have shifted in between. Pure functions only.

import { displayTitle, UNTITLED_DISPLAY_TITLE } from '../../lib/utils';
import type { GraphAnalysisNode, GraphAnalysisResult, GraphCluster, GraphMode } from '../../types';

/** The selection as the writer made it, for one analysis mode. */
export interface StoredGraphSelection {
  mode: GraphMode;
  /** The selected note, or null when only a cluster is selected. */
  nodeId: string | null;
  /** The selected cluster's members (empty for a note outside every cluster). Cluster ids and
   * labels are not stable (ids are positions in one clustering run; labels follow the members'
   * categories, so naming a cluster renames it), so a cluster-only selection is found again by
   * its members. */
  clusterMemberIds: string[];
}

/** A cluster-only selection holds when a cluster still contains more than this share of the
 * notes it had; below it the group has changed enough that showing it would mislead. */
export const RESTORED_CLUSTER_MINIMUM_SHARED_MEMBER_FRACTION = 0.5;

/** The selection resolved against the current result: everything here exists in it. */
export interface ResolvedGraphSelection {
  node: GraphAnalysisNode | null;
  cluster: GraphCluster | null;
  /** The cluster's members in display order, or empty when no cluster is selected. */
  clusterMembers: GraphAnalysisNode[];
}

export const EMPTY_GRAPH_SELECTION: ResolvedGraphSelection = { node: null, cluster: null, clusterMembers: [] };

/** A node belongs to a drawn cluster region only when it is clustered and has a signal; the
 * canvas draws the same membership. */
export function nodeBelongsToCluster(node: GraphAnalysisNode): node is GraphAnalysisNode & { cluster_id: number } {
  return node.cluster_id != null && !node.outlier && !node.no_semantic_signal;
}

/** The title a graph label or member row shows: untitled notes borrow their opening words. Core
 * sends "(untitled)" for an empty title (graph_analysis/nodes.rs), which is a placeholder too:
 * without this, every untitled member of a cluster would read the same. */
export function graphNodeTitle(node: GraphAnalysisNode): string {
  const title = node.title === UNTITLED_DISPLAY_TITLE ? '' : node.title;
  return displayTitle(title, node.summary, node.body_first_line);
}

/** Members of each drawn cluster, in result order. */
export function groupNodesByCluster(nodes: readonly GraphAnalysisNode[]): Map<number, GraphAnalysisNode[]> {
  const groups = new Map<number, GraphAnalysisNode[]>();
  for (const node of nodes) {
    if (!nodeBelongsToCluster(node)) continue;
    const members = groups.get(node.cluster_id) ?? [];
    members.push(node);
    groups.set(node.cluster_id, members);
  }
  return groups;
}

/** Member rows read alphabetically so a writer can find a note by name with the keyboard. */
function membersInDisplayOrder(members: readonly GraphAnalysisNode[]): GraphAnalysisNode[] {
  return [...members].sort((left, right) => graphNodeTitle(left).localeCompare(graphNodeTitle(right)));
}

/** Clusters that have members on the canvas, largest first, for the cluster list. Counted by those
 * members: core's count includes outliers and notes without a signal, which an opened cluster does
 * not list. */
export function clustersWithMembers(result: GraphAnalysisResult): GraphCluster[] {
  const groups = groupNodesByCluster(result.nodes);
  return result.clusters
    .map((cluster) => ({ ...cluster, node_count: groups.get(cluster.id)?.length ?? 0 }))
    .filter((cluster) => cluster.node_count > 0)
    .sort((left, right) => right.node_count - left.node_count || left.label.localeCompare(right.label));
}

/** Selecting a note also selects its cluster, so the member list shows where it sits. */
export function selectionForNode(result: GraphAnalysisResult, nodeId: string): StoredGraphSelection {
  const node = result.nodes.find((candidate) => candidate.id === nodeId);
  const cluster = node && nodeBelongsToCluster(node)
    ? result.clusters.find((candidate) => candidate.id === node.cluster_id) ?? null
    : null;
  const clusterMemberIds = cluster ? (groupNodesByCluster(result.nodes).get(cluster.id) ?? []).map((member) => member.id) : [];
  return { mode: result.mode, nodeId, clusterMemberIds };
}

export function selectionForCluster(result: GraphAnalysisResult, cluster: GraphCluster): StoredGraphSelection {
  const clusterMemberIds = (groupNodesByCluster(result.nodes).get(cluster.id) ?? []).map((member) => member.id);
  return { mode: result.mode, nodeId: null, clusterMemberIds };
}

/** The cluster that kept most of `storedMemberIds`, when it kept more than the minimum share. */
function clusterHoldingStoredMembers(
  result: GraphAnalysisResult, groups: ReadonlyMap<number, GraphAnalysisNode[]>, storedMemberIds: readonly string[],
): GraphCluster | null {
  if (storedMemberIds.length === 0) return null;
  const stored = new Set(storedMemberIds);
  let best: { cluster: GraphCluster; sharedCount: number } | null = null;
  for (const cluster of result.clusters) {
    const sharedCount = (groups.get(cluster.id) ?? []).filter((member) => stored.has(member.id)).length;
    if (!best || sharedCount > best.sharedCount) best = { cluster, sharedCount };
  }
  const minimumShared = storedMemberIds.length * RESTORED_CLUSTER_MINIMUM_SHARED_MEMBER_FRACTION;
  return best && best.sharedCount > minimumShared ? best.cluster : null;
}

/**
 * The stored selection, as far as it still holds in `result`. A note that still exists keeps its
 * selection and takes its current cluster (the note is what the writer picked); a cluster-only
 * selection follows the cluster that kept most of its members. Anything else resolves to nothing
 * selected rather than to a different group.
 */
export function resolveGraphSelection(
  result: GraphAnalysisResult,
  stored: StoredGraphSelection | null,
): ResolvedGraphSelection {
  if (!stored || stored.mode !== result.mode) return EMPTY_GRAPH_SELECTION;
  const groups = groupNodesByCluster(result.nodes);
  const node = stored.nodeId === null
    ? null
    : result.nodes.find((candidate) => candidate.id === stored.nodeId) ?? null;
  if (stored.nodeId !== null && !node) return EMPTY_GRAPH_SELECTION;
  const cluster = node
    ? (nodeBelongsToCluster(node) ? result.clusters.find((candidate) => candidate.id === node.cluster_id) ?? null : null)
    : clusterHoldingStoredMembers(result, groups, stored.clusterMemberIds);
  if (!node && !cluster) return EMPTY_GRAPH_SELECTION;
  return { node, cluster, clusterMembers: cluster ? membersInDisplayOrder(groups.get(cluster.id) ?? []) : [] };
}
