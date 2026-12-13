import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { DuplicateQueuePicker } from './DuplicateQueuePicker';
import { queueStepAccessibleName } from './duplicateReviewQueue';
import type { DuplicateReviewPair } from '../../types';

afterEach(cleanup);

function pair(aTitle: string, bTitle: string, index: number): DuplicateReviewPair {
  return {
    a_id: `a${index}`, a_title: aTitle, b_id: `b${index}`, b_title: bTitle,
    similarity: 0.8, kind: 'near_duplicate', score: 0.9, direction: 'mutual',
    a_position: null, b_position: null, merge_target_id: `a${index}`, link_from_id: `b${index}`,
  };
}

const QUEUE = [
  pair('Long note', 'Short note', 0),
  pair('Other note', 'Short note', 1),
  pair('Third note', 'Fourth note', 2),
];

describe('DuplicateQueuePicker accessible names', () => {
  it('names Previous and Next after the pair each moves to, and the bare step at the ends', () => {
    const { unmount } = render(
      <DuplicateQueuePicker queue={QUEUE} selectedIndex={1} onSelectIndex={() => undefined} />,
    );
    expect(screen.getByRole('button', { name: 'Previous pair, 1 of 3: Long note · Short note' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Next pair, 3 of 3: Third note · Fourth note' })).toBeTruthy();
    unmount();

    expect(queueStepAccessibleName('Previous', -1, QUEUE)).toBe('Previous pair');
    expect(queueStepAccessibleName('Next', QUEUE.length, QUEUE)).toBe('Next pair');
  });
});
