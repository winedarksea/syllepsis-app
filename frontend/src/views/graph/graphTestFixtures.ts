// Graph analysis results for the Graph selection tests: two clusters ("Trials" and "Methods") and
// one outlier, with similarity and book-order edges, small enough to read in a test.

import type { GraphAnalysisNode, GraphAnalysisResult } from '../../types';

/** jsdom has no IntersectionObserver: stub it (vi.stubGlobal) with one that never reports a row, or
 * one that reports every row at once. */
export class InertIntersectionObserver {
  observe() {}
  disconnect() {}
}

export class EveryRowOnScreenObserver extends InertIntersectionObserver {
  private readonly report: IntersectionObserverCallback;

  constructor(report: IntersectionObserverCallback) {
    super();
    this.report = report;
  }

  override observe() {
    this.report([{ isIntersecting: true } as IntersectionObserverEntry], this as unknown as IntersectionObserver);
  }
}

export function graphTestNode(id: string, overrides: Partial<GraphAnalysisNode> = {}): GraphAnalysisNode {
  return {
    id,
    type: 'note',
    title: id,
    summary: '',
    body_first_line: '',
    categories: [],
    classification: 'note',
    priority: 'standard',
    starred: false,
    created: '2026-11-01T00:00:00Z',
    updated: '2026-11-02T00:00:00Z',
    x: 0.5,
    y: 0.5,
    cluster_id: null,
    outlier: false,
    no_semantic_signal: false,
    ...overrides,
  };
}

/** Trials: trial-1..3 (#trials, trial-2 also #angles); Methods: method-a, method-b; one outlier. */
export function twoClusterGraphResult(overrides: Partial<GraphAnalysisResult> = {}): GraphAnalysisResult {
  const nodes = [
    graphTestNode('trial-1', { title: 'Trial 1', categories: ['trials'], cluster_id: 0, x: 0.2, y: 0.2 }),
    graphTestNode('trial-2', { title: 'Trial 2', categories: ['trials', 'angles'], cluster_id: 0, x: 0.25, y: 0.25 }),
    graphTestNode('trial-3', { title: '(untitled)', body_first_line: 'Mounting angle retest', categories: ['trials'], cluster_id: 0, x: 0.3, y: 0.2 }),
    graphTestNode('method-a', { title: 'Method A', categories: ['methods'], cluster_id: 1, x: 0.7, y: 0.7 }),
    graphTestNode('method-b', { title: 'Method B', categories: [], cluster_id: 1, x: 0.75, y: 0.72 }),
    graphTestNode('stray', { title: 'Stray thought', cluster_id: null, outlier: true, x: 0.5, y: 0.9 }),
  ];
  return {
    mode: 'pillars',
    nodes,
    clusters: [
      { id: 0, label: 'Trials', node_count: 3 },
      { id: 1, label: 'Methods', node_count: 2 },
    ],
    semantic_edges: [
      { source: 'trial-1', target: 'trial-2', similarity: 0.71 },
      { source: 'trial-1', target: 'trial-3', similarity: 0.83 },
      { source: 'trial-2', target: 'method-a', similarity: 0.95 },
      { source: 'stray', target: 'method-b', similarity: 0.4 },
    ],
    // trial-2 comes after trial-1 in the book.
    prior_edges: [{ source: 'trial-2', target: 'trial-1' }],
    link_edges: [],
    provider: { id: 'test-embedder', semantic: true },
    summary: {
      note_count: nodes.length, embedded_note_count: nodes.length, cluster_count: 2, outlier_count: 1,
      no_signal_count: 0, semantic_edge_candidate_count: 4,
    },
    ...overrides,
  };
}
