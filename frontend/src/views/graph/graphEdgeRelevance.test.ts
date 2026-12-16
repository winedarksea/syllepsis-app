import { describe, expect, it } from 'vitest';
import { graphNodeIdsNearSelection } from './graphEdgeRelevance';

const LINKS = [{ source: 'a', target: 'b' }, { source: 'c', target: 'd' }];
const SIMILAR = [{ source: 'a', target: 'e', similarity: 0.6 }];
const near = (nodeId: string | null, memberIds: string[]) => {
  const ids = graphNodeIdsNearSelection({ nodeId, clusterMemberIds: new Set(memberIds) }, LINKS, SIMILAR);
  return ids && [...ids].sort();
};

describe('what stays at full strength around a selection', () => {
  it('is everything when nothing is selected', () => {
    expect(near(null, [])).toBeNull();
  });

  it('is a cluster and the notes linked with any of its members', () => {
    expect(near(null, ['a', 'c'])).toEqual(['a', 'b', 'c', 'd']);
  });

  it('is a selected note’s cluster and its own neighbours, not its cluster mates’', () => {
    expect(near('a', ['a', 'c'])).toEqual(['a', 'b', 'c', 'e']);
  });
});
