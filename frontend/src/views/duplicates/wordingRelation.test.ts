import { describe, expect, it } from 'vitest';
import type { WordingDifference } from '../../types';
import { mostTellingDifference, wordingRelationIsWorthStating, wordingRelationParts } from './wordingRelation';

function difference(ownText: string, otherText: string, isValue = false): WordingDifference {
  const range = { byte_start: 0, byte_end: 1 };
  return { own_text: ownText, other_text: otherText, own_range: range, other_range: range, is_value: isValue };
}

const lineOf = (...args: Parameters<typeof wordingRelationParts>) => {
  const parts = wordingRelationParts(...args);
  return [parts.label, parts.difference.map((part) => part.text).join('')].filter(Boolean).join(' · ');
};

describe('wording relation', () => {
  it('names both values, or the one side that has extra words', () => {
    expect(lineOf('different_values', difference('10°', '20°', true))).toBe('Different values · 10° and 20°');
    expect(lineOf('similar_wording', difference('', 'every session'))).toBe('Similar wording · only one has every session');
    expect(lineOf('same_text', null)).toBe('Same text in two notes');
  });

  it('cuts a long difference on the line', () => {
    expect(lineOf('similar_wording', difference('a'.repeat(60), 'b'))).toBe(`Similar wording · ${'a'.repeat(40)}… and b`);
  });

  it('prefers a changed number to changed words, and those to added ones', () => {
    const [added, replaced, value] = [difference('', 'new'), difference('old', 'new'), difference('1', '2', true)];
    expect(mostTellingDifference({ relation: 'different_values', differences: [added, replaced, value] })).toBe(value);
    expect(mostTellingDifference({ relation: 'similar_wording', differences: [added, replaced] })).toBe(replaced);
    expect(mostTellingDifference({ relation: 'similar_wording', differences: [] })).toBeNull();
  });

  it('claims no similarity it cannot show', () => {
    expect(wordingRelationIsWorthStating({ relation: 'similar_wording', differences: [] })).toBe(false);
    expect(wordingRelationIsWorthStating({ relation: 'same_text', differences: [] })).toBe(true);
  });
});
