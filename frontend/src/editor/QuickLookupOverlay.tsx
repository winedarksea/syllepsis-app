// The note lookup opened from the body while writing (⌘K, or Insert ▸ Link to a note): type to
// find a note, Enter peeks at it, ⌘/Ctrl+Enter inserts a link to it at the caret, Escape goes
// back to the same caret. Presentational: QuickLookupLauncher owns the query, the caret and what
// each key does, so the query survives a peek.

import { useEffect, useId, useRef, type KeyboardEvent } from 'react';
import { Dialog } from '../components/Dialog';
import { DescribedErrorMessage } from '../components/DescribedErrorMessage';
import { markdownToPlainPreview } from '../lib/utils';
import type { SearchHit } from '../types';
import { searchHitTitle } from '../views/search/searchHitTitle';
import { insertLinkKeysLabel, isInsertLinkChord } from './quickLookupKeys';
import type { QuickLookupResults } from './useQuickLookupResults';
import './QuickLookupOverlay.css';

/** Where the query matched, as one line under the title. */
function hitContext(hit: SearchHit): string | null {
  const passage = hit.passages[0];
  if (passage) return passage.heading ? `${passage.heading} · ${passage.excerpt}` : passage.excerpt;
  return markdownToPlainPreview(hit.snippet) || null;
}

export interface QuickLookupOverlayProps {
  query: string;
  onQueryChange: (query: string) => void;
  results: QuickLookupResults;
  highlightedIndex: number;
  onHighlightedIndexChange: (index: number) => void;
  onPeek: (hit: SearchHit) => void;
  onInsertLink: (hit: SearchHit) => void;
  /** False when there is no caret to insert at; inserting is then not offered. */
  canInsertLink: boolean;
  onClose: () => void;
}

export function QuickLookupOverlay({
  query, onQueryChange, results, highlightedIndex, onHighlightedIndexChange,
  onPeek, onInsertLink, canInsertLink, onClose,
}: QuickLookupOverlayProps) {
  const inputRef = useRef<HTMLInputElement>(null);
  const listId = useId();
  const optionIdPrefix = useId();
  const hits = results.status === 'done' ? results.hits : [];
  const highlightedHit = hits[highlightedIndex] ?? null;

  // Back from a peek: the query is still there, so select it for an easy retype.
  useEffect(() => { inputRef.current?.select(); }, []);

  const handleInputKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      if (hits.length === 0) return;
      const step = event.key === 'ArrowDown' ? 1 : -1;
      onHighlightedIndexChange((highlightedIndex + step + hits.length) % hits.length);
      return;
    }
    if (event.key !== 'Enter' || !highlightedHit) return;
    event.preventDefault();
    if (isInsertLinkChord(event)) {
      if (canInsertLink) onInsertLink(highlightedHit);
      return;
    }
    if (!event.metaKey && !event.ctrlKey && !event.altKey) onPeek(highlightedHit);
  };

  return (
    <Dialog
      open
      onClose={onClose}
      title="Link to a note"
      size="lg"
      className="quick-lookup"
      backdropClassName="quick-lookup-backdrop"
      initialFocusRef={inputRef}
      actions={<>
        <button type="button" className="btn btn--ghost" onClick={onClose}>Back to writing</button>
        <button type="button" className="btn" disabled={!highlightedHit} onClick={() => highlightedHit && onPeek(highlightedHit)}>
          Peek
        </button>
        {canInsertLink && (
          <button
            type="button"
            className="btn btn--primary"
            disabled={!highlightedHit}
            onClick={() => highlightedHit && onInsertLink(highlightedHit)}
          >
            Insert link
          </button>
        )}
      </>}
    >
      <input
        ref={inputRef}
        className="quick-lookup-input"
        type="search"
        role="combobox"
        aria-label="Find a note"
        aria-expanded={hits.length > 0}
        aria-controls={listId}
        aria-activedescendant={highlightedHit ? `${optionIdPrefix}-${highlightedIndex}` : undefined}
        aria-autocomplete="list"
        placeholder="Find a note by its title or words in it"
        value={query}
        onChange={(event) => onQueryChange(event.target.value)}
        onKeyDown={handleInputKeyDown}
      />
      <p className="quick-lookup-hint">
        Enter to peek{canInsertLink ? ` · ${insertLinkKeysLabel()} to insert a link` : ''} · Esc to go back
      </p>
      {results.status === 'searching' && <p className="quick-lookup-status" role="status">Searching…</p>}
      {results.status === 'failed' && <DescribedErrorMessage error={results.error} prefix="Search failed: " />}
      {results.status === 'done' && hits.length === 0 && (
        <p className="quick-lookup-status" role="status">No notes match “{query.trim()}”.</p>
      )}
      <ul className="quick-lookup-results" id={listId} role="listbox" aria-label="Matching notes">
        {hits.map((hit, index) => {
          const context = hitContext(hit);
          return (
            <li
              key={hit.note_id}
              id={`${optionIdPrefix}-${index}`}
              role="option"
              aria-selected={index === highlightedIndex}
              className={`quick-lookup-result${index === highlightedIndex ? ' quick-lookup-result--highlighted' : ''}`}
              // The input keeps focus (and the typed query) while a row is picked with the pointer.
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => { onHighlightedIndexChange(index); onPeek(hit); }}
            >
              <span className="quick-lookup-result-title">{searchHitTitle(hit)}</span>
              {context && <span className="quick-lookup-result-context">{context}</span>}
            </li>
          );
        })}
      </ul>
    </Dialog>
  );
}
