// How two overlapping notes relate, in words (core search::wording_difference). It names what differs
// and claims nothing more: whether the notes contradict each other is the writer's judgment.

import type { WordingComparison, WordingDifference, WordingRelation } from '../../types';

/** A longer difference is cut on this line; the comparison marks all of it. */
const NAMED_DIFFERENCE_MAX_CHARACTERS = 40;

export interface WordingRelationParts {
  label: string;
  /** The differing words, quoted, with what joins them; empty when the label says it all. */
  difference: ({ text: string; isDifference: boolean })[];
}

function shortened(text: string): string {
  const characters = [...text];
  return characters.length > NAMED_DIFFERENCE_MAX_CHARACTERS
    ? `${characters.slice(0, NAMED_DIFFERENCE_MAX_CHARACTERS).join('').trimEnd()}…`
    : text;
}

export function wordingRelationParts(
  relation: WordingRelation | null | undefined,
  difference: WordingDifference | null | undefined,
): WordingRelationParts {
  if (relation === 'same_text') return { label: 'Same text in two notes', difference: [] };
  if (relation === 'contained_text') return { label: 'Same text, inside a longer note', difference: [] };
  if (!relation) return { label: 'Similar text', difference: [] };
  const label = relation === 'different_values' ? 'Different values' : 'Similar wording';
  const texts = [difference?.own_text, difference?.other_text].filter((text): text is string => Boolean(text));
  if (texts.length === 0) return { label, difference: [] };
  if (texts.length === 1) {
    return { label, difference: [{ text: 'only one has ', isDifference: false }, { text: shortened(texts[0]), isDifference: true }] };
  }
  return {
    label,
    difference: [
      { text: shortened(texts[0]), isDifference: true },
      { text: ' and ', isDifference: false },
      { text: shortened(texts[1]), isDifference: true },
    ],
  };
}

/** Core's rule (`WordingComparison::most_telling_difference`): a changed number, else replaced
 * words, else added or dropped ones. */
export function mostTellingDifference(comparison: WordingComparison): WordingDifference | null {
  const { differences } = comparison;
  return differences.find((difference) => difference.is_value)
    ?? differences.find((difference) => difference.own_text && difference.other_text)
    ?? differences[0]
    ?? null;
}

/** Two notes picked by hand may have nothing in common; core then answers "similar" with nothing to
 * show for it, which would be a false claim above the two texts. */
export function wordingRelationIsWorthStating(comparison: WordingComparison): boolean {
  return comparison.relation !== 'similar_wording' || comparison.differences.length > 0;
}
