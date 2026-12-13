import { describe, expect, it } from 'vitest';
import type { RelatedNote } from '../../types';
import { RELATED_BY_SIMILARITY_REASON, relatedNoteReason } from './relatedNoteReason';

function related(overrides: Partial<RelatedNote>): RelatedNote {
  return {
    note_id: 'n', title: 'T', summary: '', categories: [], similarity: 0.8, raw_similarity: 0.8, shares_category: false,
    ...overrides,
  };
}

describe('relatedNoteReason', () => {
  it('names the first category both notes share', () => {
    expect(relatedNoteReason(related({ shares_category: true, categories: ['setup', 'trials'] }), ['trials'])).toBe('Shares #trials');
  });

  it('falls back to similarity when nothing is shared', () => {
    expect(relatedNoteReason(related({ categories: ['setup'] }), ['trials'])).toBe(RELATED_BY_SIMILARITY_REASON);
  });

  it('still says a category is shared when the shared one is not in the list it was given', () => {
    expect(relatedNoteReason(related({ shares_category: true, categories: [] }), ['trials'])).toBe('Shares a category');
  });
});
