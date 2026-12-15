import { describe, expect, it } from 'vitest';
import type { TaskHandoffRecord } from '../../types';
import {
  continuationLineText, describeContinuationCounts, describeHandoffCounts, followUpChoiceLabel, handoffLineText,
} from './taskHandoff';

const HANDOFF: TaskHandoffRecord = {
  follow_up_id: 'follow', handed_off_on: '2026-07-04',
  completed_count: 1, carried_count: 1, new_count: 1, left_behind_count: 1,
};

describe('handoff wording', () => {
  it('tells completed, carried, left behind and new work apart', () => {
    expect(handoffLineText('done', HANDOFF)).toBe('Done · 1 completed · 1 carried forward · 1 left behind · 1 new in follow-up');
    expect(describeContinuationCounts({ copied_count: 2, new_count: 1 })).toBe('2 copied + 1 new');
  });

  it('leaves zero counts out', () => {
    expect(describeHandoffCounts({ completed_count: 1, carried_count: 2, new_count: 0, left_behind_count: 0 }))
      .toBe('1 completed · 2 carried forward');
    expect(continuationLineText({ original_id: 'o', created_on: '2026-07-04', copied_count: 0, new_count: 2 })).toBe('Follow-up: 2 new');
  });

  it('states no counts once the task was reopened, even if it is done again', () => {
    for (const [status, record] of [
      ['active', { ...HANDOFF, reopened: true }], ['done', { ...HANDOFF, reopened: true }],
      // Reopened in the editor's unsaved draft: the record is not marked yet.
      ['active', HANDOFF],
    ] as const) {
      const line = handoffLineText(status, record);
      expect(line).toMatch(/^Handed off .*2026, then reopened$/);
      expect(line).not.toMatch(/completed|carried/);
    }
  });
});

describe('followUpChoiceLabel', () => {
  it('offers a follow-up on open and done tasks, not on cancelled or already handed-off ones', () => {
    expect(followUpChoiceLabel(null, null)).toBe('Finish with follow-up…');
    expect(followUpChoiceLabel('active', null)).toBe('Finish with follow-up…');
    expect(followUpChoiceLabel('done', null)).toBe('Add a follow-up…');
    expect(followUpChoiceLabel('done', { ...HANDOFF, reopened: true })).toBe('Add a follow-up…');
    expect(followUpChoiceLabel('done', HANDOFF)).toBeNull();
    expect(followUpChoiceLabel('cancelled', null)).toBeNull();
  });
});
