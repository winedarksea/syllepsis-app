// Results for the editor's note lookup (⌘K while writing): the book's own search, words only.
// The meaning half would wait on the query model, seconds on a phone, while the person is
// mid-sentence; a word match on titles and text is usually what finding a note to link needs.
// When words fail, `searchByMeaning` runs the full search for the query as it stands; any change
// to the query goes back to words, so typing never starts the model.

import { useCallback, useEffect, useState } from 'react';
import { api } from '../lib/api';
import { describeError, type DescribedError } from '../lib/describeError';
import type { SearchHit } from '../types';
import { buildBackendSearchFilter, DEFAULT_SEARCH_FILTERS } from '../views/search/searchFilters';

export const QUICK_LOOKUP_CONFIG = {
  /** Typing pauses this long before a search runs, so each keystroke does not query the book. */
  searchDebounceMilliseconds: 150,
  /** Notes shown: a lookup is for picking a note, not browsing. */
  maximumResults: 8,
} as const;

export type QuickLookupSearchMode = 'words' | 'meaning';

export type QuickLookupResults =
  | { status: 'idle' }
  | { status: 'searching'; mode: QuickLookupSearchMode }
  | { status: 'done'; mode: QuickLookupSearchMode; hits: SearchHit[] }
  | { status: 'failed'; mode: QuickLookupSearchMode; error: DescribedError };

export interface QuickLookupSearch {
  results: QuickLookupResults;
  /** Searches the current query by words and meaning, once. */
  searchByMeaning: () => void;
}

/** Hits for `query`, minus `excludedNoteId` (the note being written: a link to itself is noise). */
export function useQuickLookupResults(query: string, excludedNoteId: string): QuickLookupSearch {
  const [results, setResults] = useState<QuickLookupResults>({ status: 'idle' });
  const trimmedQuery = query.trim();
  const [queryToSearchByMeaning, setQueryToSearchByMeaning] = useState<string | null>(null);
  const mode: QuickLookupSearchMode = trimmedQuery !== '' && queryToSearchByMeaning === trimmedQuery ? 'meaning' : 'words';

  // Forgotten once the query moves on: typing the same words again is not asking again.
  useEffect(() => {
    setQueryToSearchByMeaning((requested) => (requested === trimmedQuery ? requested : null));
  }, [trimmedQuery]);

  useEffect(() => {
    if (!trimmedQuery) {
      setResults({ status: 'idle' });
      return;
    }
    let cancelled = false;
    setResults({ status: 'searching', mode });
    const timer = setTimeout(() => {
      api.search(trimmedQuery, buildBackendSearchFilter(DEFAULT_SEARCH_FILTERS), { lexicalOnly: mode === 'words' })
        .then((found) => {
          if (cancelled) return;
          const hits = found.hits
            .filter((hit) => hit.note_id !== excludedNoteId)
            .slice(0, QUICK_LOOKUP_CONFIG.maximumResults);
          setResults({ status: 'done', mode, hits });
        })
        .catch((error) => { if (!cancelled) setResults({ status: 'failed', mode, error: describeError(error) }); });
    }, mode === 'words' ? QUICK_LOOKUP_CONFIG.searchDebounceMilliseconds : 0);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [excludedNoteId, mode, trimmedQuery]);

  const searchByMeaning = useCallback(() => setQueryToSearchByMeaning(trimmedQuery), [trimmedQuery]);
  return { results, searchByMeaning };
}
