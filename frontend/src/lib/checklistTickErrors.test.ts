import { describe, expect, it } from 'vitest';
import type { NoteChecklist } from '../types';
import { StaleChecklistError, toChecklistTickError } from './checklistTickErrors';

const currentChecklist: NoteChecklist = {
  note_id: 'note-a', revision: 'r2', items: [{ index: 0, status: 'open', text: 'call' }], progress: { done: 0, total: 1 },
};

describe('toChecklistTickError', () => {
  it('carries the current checklist of a stale refusal', () => {
    const error = toChecklistTickError({ kind: 'stale_checklist', message: 'changed', current_checklist: currentChecklist });
    expect(error).toBeInstanceOf(StaleChecklistError);
    expect((error as StaleChecklistError).currentChecklist).toEqual(currentChecklist);
    expect((error as StaleChecklistError).message).toBe('changed');
  });

  it('reads any other refusal as its message and leaves foreign errors alone', () => {
    expect(toChecklistTickError({ kind: 'failed', message: 'PIN-locked' })).toBe('PIN-locked');
    expect(toChecklistTickError('bridge down')).toBe('bridge down');
    const foreign = new Error('x');
    expect(toChecklistTickError(foreign)).toBe(foreign);
  });
});
