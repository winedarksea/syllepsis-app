// Text for search passages: the excerpt with the query's words marked, and the row's match label.

import type { ReactNode } from 'react';
import { wordsInText } from '../../lib/wordsInText';
import type { SearchHit } from '../../types';

/** Shorter query words ("a", "of", "to") would mark half the excerpt. */
export const MINIMUM_HIGHLIGHTED_QUERY_WORD_CHARS = 3;

function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/** The excerpt with the query's words marked, so the reader sees why it matched. */
export function excerptWithQueryWordsMarked(excerpt: string, query: string): ReactNode[] {
  const words = [...new Set(wordsInText(query.toLowerCase()))]
    .filter((word) => word.length >= MINIMUM_HIGHLIGHTED_QUERY_WORD_CHARS)
    .sort((left, right) => right.length - left.length);
  if (words.length === 0) return [excerpt];
  const wordPattern = new RegExp(`(${words.map(escapeRegExp).join('|')})`, 'giu');
  // split with one capture group puts the matches at the odd indexes.
  return excerpt.split(wordPattern).map((part, partIndex) => (partIndex % 2 === 1
    ? <mark key={partIndex} className="sv-passage__match">{part}</mark>
    : part));
}

export const RELATED_BY_MEANING_LABEL = 'Related by meaning';

function passageCountLabel(count: number): string {
  return count === 1 ? '1 passage' : `${count} passages`;
}

/** "2 passages" for literal matches, or "Showing 2 passages" when the row is at the book's
 * passage cap (`passageCap`, null when unknown) and the backend may have trimmed more; "Related by
 * meaning" when the note matched only by meaning (a meaning passage, or no passage and no exact or
 * keyword signal). */
export function hitMatchLabel(hit: SearchHit, passageCap: number | null): string | null {
  const { passages, ranking_signals: signals } = hit;
  if (passages.length === 0) {
    const matchedOnlyByMeaning = signals.exact === 0 && signals.bm25 === 0 && signals.vector > 0;
    return matchedOnlyByMeaning ? RELATED_BY_MEANING_LABEL : null;
  }
  if (passages.every((passage) => passage.match_kind === 'meaning')) return RELATED_BY_MEANING_LABEL;
  const atPassageCap = passageCap !== null && passages.length >= passageCap;
  return atPassageCap ? `Showing ${passageCountLabel(passages.length)}` : passageCountLabel(passages.length);
}
