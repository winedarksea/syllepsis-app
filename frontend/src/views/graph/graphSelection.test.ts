import { describe, expect, it } from 'vitest';
import {
  clustersWithMembers, graphNodeTitle, resolveGraphSelection, selectionForCluster, selectionForNode,
} from './graphSelection';
import { graphTestNode, twoClusterGraphResult } from './graphTestFixtures';

describe('graph selection', () => {
  it('selecting a note selects its cluster, with members in title order', () => {
    const result = twoClusterGraphResult();
    const resolved = resolveGraphSelection(result, selectionForNode(result, 'trial-2'));
    expect(resolved.node?.id).toBe('trial-2');
    expect(resolved.cluster?.label).toBe('Trials');
    expect(resolved.clusterMembers.map(graphNodeTitle)).toEqual(['Mounting angle retest', 'Trial 1', 'Trial 2']);
  });

  it('an outlier is selected on its own, with no cluster', () => {
    const result = twoClusterGraphResult();
    const resolved = resolveGraphSelection(result, selectionForNode(result, 'stray'));
    expect(resolved.node?.id).toBe('stray');
    expect(resolved.cluster).toBeNull();
    expect(resolved.clusterMembers).toEqual([]);
  });

  it('drops a remembered note that is no longer in the result (trashed while away)', () => {
    const result = twoClusterGraphResult();
    const stored = selectionForNode(result, 'trial-2');
    const afterTrash = twoClusterGraphResult({ nodes: result.nodes.filter((node) => node.id !== 'trial-2') });
    expect(resolveGraphSelection(afterTrash, stored).node).toBeNull();
    expect(resolveGraphSelection(afterTrash, stored).cluster).toBeNull();
  });

  it('a remembered cluster follows its members when the clustering renumbers and renames it', () => {
    const result = twoClusterGraphResult();
    const stored = selectionForCluster(result, result.clusters[0]);
    const renumbered = twoClusterGraphResult({
      nodes: result.nodes.map((node) => ({
        ...node,
        cluster_id: node.cluster_id === null ? null : 1 - node.cluster_id,
      })),
      clusters: [{ id: 0, label: 'Methods', node_count: 2 }, { id: 1, label: 'Sound trials', node_count: 3 }],
    });
    const resolved = resolveGraphSelection(renumbered, stored);
    expect(resolved.cluster?.label).toBe('Sound trials');
    expect(resolved.clusterMembers).toHaveLength(3);
  });

  it('does not restore a cluster that kept too few of its members', () => {
    const result = twoClusterGraphResult();
    const stored = selectionForCluster(result, result.clusters[0]);
    const scattered = twoClusterGraphResult({
      nodes: result.nodes.map((node) => {
        if (node.id === 'trial-1') return { ...node, cluster_id: 1 };
        if (node.id === 'trial-2') return { ...node, cluster_id: null, outlier: true };
        return node;
      }),
    });
    expect(resolveGraphSelection(scattered, stored).cluster).toBeNull();
  });

  it('a selection from another analysis mode does not apply', () => {
    const result = twoClusterGraphResult();
    const stored = selectionForNode(result, 'trial-1');
    expect(resolveGraphSelection({ ...result, mode: 'communities' }, stored).node).toBeNull();
  });

  it('lists clusters that have members on the map, largest first', () => {
    const result = twoClusterGraphResult({
      clusters: [...twoClusterGraphResult().clusters, { id: 7, label: 'Empty', node_count: 0 }],
    });
    expect(clustersWithMembers(result).map((cluster) => cluster.label)).toEqual(['Trials', 'Methods']);
  });

  it('counts the notes an opened cluster lists, not those core left outside it', () => {
    const base = twoClusterGraphResult();
    const result = { ...base, clusters: base.clusters.map((cluster) => ({ ...cluster, node_count: 90 })) };
    expect(clustersWithMembers(result).map((cluster) => cluster.node_count)).toEqual([3, 2]);
  });

  it('names an untitled note by its opening words', () => {
    expect(graphNodeTitle(graphTestNode('n', { title: '', body_first_line: 'Opening words' }))).toBe('Opening words');
  });

  it('treats core’s "(untitled)" placeholder as no title', () => {
    // Core's graph_analysis_node substitutes "(untitled)" for an empty title.
    expect(graphNodeTitle(graphTestNode('n', { title: '(untitled)', body_first_line: 'Calibrate SPL' }))).toBe('Calibrate SPL');
  });
});
