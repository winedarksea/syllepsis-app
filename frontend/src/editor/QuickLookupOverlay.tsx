// The note lookup opened from the body while writing (⌘K, or Insert ▸ Link to existing note): type to
// find a note or a passage in it, Enter peeks at it, ⌘/Ctrl+Enter inserts a link to it at the
// caret, Escape goes back to the same caret. Presentational: QuickLookupLauncher owns the query,
// the caret and what each key does, so the query and the chosen option survive a peek.

import { useEffect, useId, useRef, type KeyboardEvent } from 'react';
import { Dialog } from '../components/Dialog';
import { DescribedErrorMessage } from '../components/DescribedErrorMessage';
import { wholeNoteLinkExplanation, type PassageLinkTarget } from '../lib/passageLinks';
import { insertLinkLabel } from './insertLinkLabel';
import { insertLinkKeysLabel, isInsertLinkChord } from './quickLookupKeys';
import type { QuickLookupOption } from './quickLookupOptions';
import { QuickLookupResultList } from './QuickLookupResultList';
import type { QuickLookupResults } from './useQuickLookupResults';
import './QuickLookupOverlay.css';

export interface QuickLookupOverlayProps {
  query: string;
  onQueryChange: (query: string) => void;
  results: QuickLookupResults;
  /** The results as selectable rows: notes and their passages. */
  options: QuickLookupOption[];
  highlightedIndex: number;
  onHighlightedIndexChange: (index: number) => void;
  /** Where a link to the highlighted passage goes; null when a note (or nothing) is highlighted. */
  highlightedPassageTarget: PassageLinkTarget | null;
  onPeek: (option: QuickLookupOption) => void;
  /** Inserts a link to the highlighted option. */
  onInsertLink: () => void;
  /** False when there is no caret to insert at; inserting is then not offered. */
  canInsertLink: boolean;
  /** False when the draft may not be rewritten; "Compare with draft" is then not offered. */
  canCompareWithDraft?: boolean;
  /** Opens the comparison of a passage option with the draft. */
  onCompareWithDraft?: (option: QuickLookupOption) => void;
  onSearchByMeaning: () => void;
  onClose: () => void;
}

function noMatchesText(query: string, results: QuickLookupResults): string {
  const searchedByMeaning = results.status === 'done' && results.mode === 'meaning';
  return `No notes match “${query.trim()}”${searchedByMeaning ? ' by words or meaning' : ''}.`;
}

export function QuickLookupOverlay({
  query, onQueryChange, results, options, highlightedIndex, onHighlightedIndexChange, highlightedPassageTarget,
  onPeek, onInsertLink, canInsertLink, canCompareWithDraft = false, onCompareWithDraft, onSearchByMeaning, onClose,
}: QuickLookupOverlayProps) {
  const inputRef = useRef<HTMLInputElement>(null);
  const listId = useId();
  const optionIdPrefix = useId();
  const optionId = (index: number) => `${optionIdPrefix}-${index}`;
  const highlightedOption = options[highlightedIndex] ?? null;

  // Back from a peek: the query is still there, so select it for an easy retype.
  useEffect(() => { inputRef.current?.select(); }, []);

  const handleInputKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      if (options.length === 0) return;
      const step = event.key === 'ArrowDown' ? 1 : -1;
      onHighlightedIndexChange((highlightedIndex + step + options.length) % options.length);
      return;
    }
    if (event.key !== 'Enter' || !highlightedOption) return;
    event.preventDefault();
    if (isInsertLinkChord(event)) {
      if (canInsertLink && !event.repeat) onInsertLink();
      return;
    }
    if (!event.metaKey && !event.ctrlKey && !event.altKey) onPeek(highlightedOption);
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
        {canInsertLink && highlightedPassageTarget?.kind === 'note' && (
          <p className="quick-lookup-link-explanation" role="status">{wholeNoteLinkExplanation(highlightedPassageTarget)}</p>
        )}
        <button type="button" className="btn btn--ghost" onClick={onClose}>Back to writing</button>
        <button type="button" className="btn" disabled={!highlightedOption} onClick={() => highlightedOption && onPeek(highlightedOption)}>
          Peek
        </button>
        {canCompareWithDraft && (
          <button
            type="button"
            className="btn"
            disabled={!highlightedOption?.passage}
            title={highlightedOption?.passage ? undefined : 'Pick a passage to compare'}
            onClick={() => highlightedOption?.passage && onCompareWithDraft?.(highlightedOption)}
          >
            Compare with draft…
          </button>
        )}
        {canInsertLink && (
          <button type="button" className="btn btn--primary" disabled={!highlightedOption} onClick={onInsertLink}>
            {insertLinkLabel(highlightedPassageTarget)}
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
        aria-expanded={options.length > 0}
        aria-controls={listId}
        aria-activedescendant={highlightedOption ? optionId(highlightedIndex) : undefined}
        aria-autocomplete="list"
        placeholder="Find a note by its title or words in it"
        value={query}
        onChange={(event) => onQueryChange(event.target.value)}
        onKeyDown={handleInputKeyDown}
      />
      <p className="quick-lookup-hint">
        Enter to peek{canInsertLink ? ` · ${insertLinkKeysLabel()} to insert a link` : ''} · Esc to go back
      </p>
      {results.status === 'searching' && (
        <p className="quick-lookup-status" role="status">{results.mode === 'meaning' ? 'Searching by meaning…' : 'Searching…'}</p>
      )}
      {results.status === 'failed' && <DescribedErrorMessage error={results.error} prefix="Search failed: " />}
      {results.status === 'done' && options.length === 0 && (
        <p className="quick-lookup-status" role="status">{noMatchesText(query, results)}</p>
      )}
      <QuickLookupResultList
        id={listId}
        options={options}
        highlightedIndex={highlightedIndex}
        optionId={optionId}
        query={query}
        onPick={(index) => { onHighlightedIndexChange(index); onPeek(options[index]); }}
      />
      {results.status === 'done' && results.mode === 'words' && (
        <button
          type="button"
          className={`btn btn--sm quick-lookup-search-by-meaning${options.length > 0 ? ' btn--ghost' : ''}`}
          // Focus goes back to the query box: this button leaves while the search runs.
          onClick={() => { inputRef.current?.focus(); onSearchByMeaning(); }}
        >
          Search by meaning
        </button>
      )}
    </Dialog>
  );
}
