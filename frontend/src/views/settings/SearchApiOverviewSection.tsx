// What the search API offers and serves: the active book and what it withholds, the MCP tool
// catalogue (read from the backend so it cannot drift), and a sample search.

import { useEffect, useState } from 'react';
import { api } from '../../lib/api';
import { describeError } from '../../lib/describeError';
import type { SearchApiOverview } from '../../types';
import { SearchApiSampleSearch } from './SearchApiSampleSearch';
import { servedNotesLine, withheldNotesLine } from './searchApiVisibility';

export function SearchApiOverviewSection() {
  const [overview, setOverview] = useState<SearchApiOverview | null>(null);
  const [errorSummary, setErrorSummary] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    api.searchApiOverview()
      .then((loaded) => { if (!cancelled) setOverview(loaded); })
      .catch((error) => { if (!cancelled) setErrorSummary(describeError(error).summary); });
    return () => { cancelled = true; };
  }, []);

  if (errorSummary) return <p className="sv-hint" role="alert">Could not load the API overview: {errorSummary}</p>;
  if (!overview) return <p className="sv-hint">Loading…</p>;

  const openBook = overview.open_book;
  return (
    <>
      <h3 className="sv-subhead">What clients can see</h3>
      {openBook ? (
        <div className="sv-api-visibility">
          <p className="sv-hint">{servedNotesLine(openBook)}</p>
          <p className="sv-hint">{withheldNotesLine(openBook)}</p>
        </div>
      ) : (
        <p className="sv-hint">No book is open, so every request answers “no book is open”.</p>
      )}

      <h3 className="sv-subhead">MCP tools</h3>
      <ul className="sv-api-tools" aria-label="MCP tools">
        {overview.tools.map((tool) => (
          <li key={tool.name} className="sv-api-tools__item">
            <code className="sv-api-tools__name">{tool.name}</code>
            <span className="sv-api-tools__description">{tool.description}</span>
          </li>
        ))}
      </ul>

      <h3 className="sv-subhead">Sample result</h3>
      <SearchApiSampleSearch bookIsOpen={openBook != null} />
    </>
  );
}
