// Results for the editor's note lookup (⌘K while writing): the book's own search, words only.
// The meaning half would wait on the query model, seconds on a phone, while the person is
// mid-sentence; a word match on titles and text is what finding a note to link needs.

import { useEffect, useState } from 'react';
import { api } from '../lib/api';
import { describeError, type DescribedError } from '../lib/describeError';
import type { SearchHit } from '../types';
import { buildBackendSearchFilter, DEFAULT_SEARCH_FILTERS } from '../views/search/searchFilters';

export const QUICK_LOOKUP_CONFIG = {
  /** Typing pauses this long before a search runs, so each keystroke does not query the book. */
  searchDebounceMilliseconds: 150,
  /** Rows shown: a lookup is for picking a note, not browsing. */
  maximumResults: 8,
} as const;

export type QuickLookupResults =
  | { status: 'idle' }
  | { status: 'searching' }
  | { status: 'done'; hits: SearchHit[] }
  | { status: 'failed'; error: DescribedError };

/** Hits for `query`, minus `excludedNoteId` (the note being written: a link to itself is noise). */
export function useQuickLookupResults(query: string, excludedNoteId: string): QuickLookupResults {
  const [results, setResults] = useState<QuickLookupResults>({ status: 'idle' });
  const trimmedQuery = query.trim();

  useEffect(() => {
    if (!trimmedQuery) {
      setResults({ status: 'idle' });
      return;
    }
    let cancelled = false;
    setResults({ status: 'searching' });
    const timer = setTimeout(() => {
      api.search(trimmedQuery, buildBackendSearchFilter(DEFAULT_SEARCH_FILTERS), { lexicalOnly: true })
        .then((found) => {
          if (cancelled) return;
          const hits = found.hits
            .filter((hit) => hit.note_id !== excludedNoteId)
            .slice(0, QUICK_LOOKUP_CONFIG.maximumResults);
          setResults({ status: 'done', hits });
        })
        .catch((error) => { if (!cancelled) setResults({ status: 'failed', error: describeError(error) }); });
    }, QUICK_LOOKUP_CONFIG.searchDebounceMilliseconds);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [excludedNoteId, trimmedQuery]);

  return results;
}
