// Why a related note is listed, in words: a shared category is a reason the reader can check,
// so it is named; otherwise the note is close in meaning (embedding similarity). The percentage
// stays out: it read as a precision the ranking does not have.

import type { RelatedNote } from '../../types';

export const RELATED_BY_SIMILARITY_REASON = 'Similar in meaning';

/** "Shares #trials" (the first category both notes carry), else the similarity reason. */
export function relatedNoteReason(related: RelatedNote, focusedNoteCategories: readonly string[]): string {
  if (related.shares_category) {
    const sharedCategory = related.categories.find((category) => focusedNoteCategories.includes(category));
    return sharedCategory ? `Shares #${sharedCategory}` : 'Shares a category';
  }
  return RELATED_BY_SIMILARITY_REASON;
}
