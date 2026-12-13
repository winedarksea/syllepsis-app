import { afterEach, describe, expect, it } from 'vitest';
import type { DuplicateReviewPair } from '../../types';
import {
  clearSkippedPairsForTests, orderSkippedPairsLast, pairKey, queueAfterAction, queuePositionLabel, recordSkippedPair,
} from './duplicateReviewQueue';

function pairOf(aId: string, bId: string): DuplicateReviewPair {
  return {
    a_id: aId, a_title: aId, b_id: bId, b_title: bId, similarity: 0.9, kind: 'near_duplicate', score: 0.9,
    direction: 'mutual', a_position: null, b_position: null, merge_target_id: aId, link_from_id: bId,
  };
}

const first = pairOf('a', 'b');
const second = pairOf('c', 'd');
const third = pairOf('e', 'a');

afterEach(() => clearSkippedPairsForTests());

describe('duplicate review queue', () => {
  it('labels the position one-based', () => {
    expect(queuePositionLabel(3, 20)).toBe('4 of 20');
  });

  it('drops the acted pair and every pair naming a merged-away note', () => {
    expect(queueAfterAction([first, second, third], second, ['a']).map(pairKey)).toEqual([]);
    expect(queueAfterAction([first, second, third], first).map(pairKey)).toEqual([pairKey(second), pairKey(third)]);
  });

  it('moves skipped pairs to the end in skip order, re-skipping moves a pair last again', () => {
    recordSkippedPair(first);
    recordSkippedPair(second);
    expect(orderSkippedPairsLast([first, second, third]).map(pairKey)).toEqual([third, first, second].map(pairKey));
    recordSkippedPair(first);
    expect(orderSkippedPairsLast([first, second, third]).map(pairKey)).toEqual([third, second, first].map(pairKey));
  });

  it('keeps the backend order with nothing skipped', () => {
    expect(orderSkippedPairsLast([third, first]).map(pairKey)).toEqual([third, first].map(pairKey));
  });
});
