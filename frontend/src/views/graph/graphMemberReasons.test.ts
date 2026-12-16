import { describe, expect, it } from 'vitest';
import { describeGraphMemberRelations, describeGroupRelations } from './graphMemberReasons';
import { groupNodesByCluster } from './graphSelection';
import { twoClusterGraphResult } from './graphTestFixtures';

describe('why a note belongs to its cluster', () => {
  const result = twoClusterGraphResult();
  const trials = groupNodesByCluster(result.nodes).get(0)!;
  const noHiddenCategories = new Set<string>();
  const relations = describeGroupRelations(trials, result, noHiddenCategories);

  it('names shared categories, the closest member in meaning and book-order neighbours', () => {
    expect(relations.get('trial-2')?.reasons).toEqual([
      'Shares #trials with 2 others',
      'Closest in meaning: “Trial 1”',
      'Follows “Trial 1” in the book',
    ]);
    expect(relations.get('trial-1')?.reasons).toContain('Followed by “Trial 2” in the book');
  });

  it('leads with a link between the two, whichever of them holds it', () => {
    const linked = describeGroupRelations(trials, {
      ...result, link_edges: [{ source: 'trial-2', target: 'trial-1' }, { source: 'trial-3', target: 'trial-1' }, { source: 'trial-1', target: 'method-a' }],
    }, noHiddenCategories);
    expect(linked.get('trial-2')?.reasons[0]).toBe('Linked with “Trial 1”');
    expect(linked.get('trial-1')?.reasons[0]).toBe('Linked with “Trial 2” and 1 more');
  });

  it('only counts similarity inside the group, so a stronger link elsewhere is not the reason', () => {
    // trial-2 is most similar to method-a (0.95), which is in another cluster.
    expect(relations.get('trial-2')?.reasons.join(' ')).not.toContain('Method A');
  });

  it('uses the untitled note’s opening words in reasons', () => {
    expect(relations.get('trial-1')?.reasons).toContain('Closest in meaning: “Mounting angle retest”');
  });

  it('never names a category marked hidden, so its name stays out of the member list', () => {
    const withTrialsHidden = describeGroupRelations(trials, result, new Set(['trials']));
    expect(withTrialsHidden.get('trial-2')?.reasons.join(' ')).not.toContain('#trials');
    expect(withTrialsHidden.get('trial-2')?.reasons).toContain('Closest in meaning: “Trial 1”');
  });

  it('falls back to what the layout did when nothing more specific explains it', () => {
    const methods = groupNodesByCluster(result.nodes).get(1)!;
    const lonely = describeGraphMemberRelations(methods[1], methods, { ...result, semantic_edges: [] }, noHiddenCategories);
    expect(lonely.reasons).toEqual(['Placed near these notes by meaning']);
  });
});
