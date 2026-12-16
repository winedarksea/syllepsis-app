// Runs a query through the exact path API clients use (same gate, same hit shape) and shows the
// passages and sources a client can read, plus the raw JSON it would receive. Works with the server off.

import { useCallback, useState } from 'react';
import { api } from '../../lib/api';
import { describeError } from '../../lib/describeError';
import type { ApiSearchHit } from '../../types';

/** Enough to show the shape without a wall of JSON. */
export const SAMPLE_SEARCH_MAX_HITS = 3;

function sourcePagesLabel(source: NonNullable<ApiSearchHit['source']>): string {
  if (source.page_start == null) return '';
  if (source.page_end == null || source.page_end === source.page_start) return `, p. ${source.page_start}`;
  return `, pp. ${source.page_start}–${source.page_end}`;
}

function SampleHitCard({ hit }: { hit: ApiSearchHit }) {
  const firstPassage = hit.passages[0];
  return (
    <div className="sv-api-sample-hit">
      <div className="sv-api-sample-hit__title">{hit.title || hit.first_line || 'Untitled note'}</div>
      {firstPassage && (
        <p className="sv-api-sample-hit__passage">
          {firstPassage.heading && <span className="sv-api-sample-hit__heading">{firstPassage.heading} · </span>}
          {firstPassage.excerpt}
        </p>
      )}
      {hit.source && (
        <p className="sv-hint">Source: {hit.source.title}{sourcePagesLabel(hit.source)}</p>
      )}
    </div>
  );
}

export function SearchApiSampleSearch({ bookIsOpen }: { bookIsOpen: boolean }) {
  const [query, setQuery] = useState('');
  const [hits, setHits] = useState<ApiSearchHit[] | null>(null);
  const [searchedQuery, setSearchedQuery] = useState('');
  const [running, setRunning] = useState(false);
  const [errorSummary, setErrorSummary] = useState<string | null>(null);

  const runSample = useCallback(async () => {
    const trimmedQuery = query.trim();
    if (!trimmedQuery) return;
    setRunning(true);
    setErrorSummary(null);
    try {
      setHits(await api.searchApiSampleSearch(trimmedQuery, SAMPLE_SEARCH_MAX_HITS));
      setSearchedQuery(trimmedQuery);
    } catch (error) {
      setHits(null);
      setErrorSummary(describeError(error).summary);
    } finally {
      setRunning(false);
    }
  }, [query]);

  if (!bookIsOpen) {
    return <p className="sv-hint">Open a book to try a sample search.</p>;
  }

  return (
    <div className="sv-api-sample">
      <form
        className="sv-token-row"
        onSubmit={(event) => { event.preventDefault(); void runSample(); }}
      >
        <input
          className="sv-input sv-api-sample__query"
          type="search"
          aria-label="Sample query"
          placeholder="Search this book as a client would"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
        <button className="btn btn--sm" type="submit" disabled={running || !query.trim()}>
          {running ? 'Searching…' : 'Run sample'}
        </button>
      </form>
      {errorSummary && <p className="sv-hint sv-api-sample__error" role="alert">{errorSummary}</p>}
      {hits && (
        <div className="sv-api-sample__result" aria-live="polite">
          <p className="sv-hint">
            {hits.length === 0
              ? `No visible note matches “${searchedQuery}”.`
              : `GET /api/search?q=${encodeURIComponent(searchedQuery)} returns ${hits.length === 1 ? '1 hit' : `${hits.length} hits`} (first ${SAMPLE_SEARCH_MAX_HITS} shown). The MCP search tool returns the same list.`}
          </p>
          {hits.map((hit) => <SampleHitCard key={hit.id} hit={hit} />)}
          {hits.length > 0 && (
            <details className="sv-api-sample__json">
              <summary>Response JSON</summary>
              <pre>{JSON.stringify(hits, null, 2)}</pre>
            </details>
          )}
        </div>
      )}
    </div>
  );
}
