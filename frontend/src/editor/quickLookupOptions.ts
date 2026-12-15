// The lookup's selectable options: each hit's note, then each of its matching passages, in one
// flat order for the arrow keys. The note comes first, so a link to the whole note is always on
// offer and stays what Enter acts on for a search by title.

import type { SearchHit, SearchHitPassage } from '../types';

export interface QuickLookupOption {
  hit: SearchHit;
  /** Null for the note itself. */
  passage: SearchHitPassage | null;
}

export function quickLookupOptions(hits: readonly SearchHit[]): QuickLookupOption[] {
  return hits.flatMap((hit) => [
    { hit, passage: null },
    ...hit.passages.map((passage) => ({ hit, passage })),
  ]);
}
