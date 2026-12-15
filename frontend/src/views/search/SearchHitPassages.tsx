// The passages under a search hit: each excerpt is its own "Open here" button that opens the note
// in Read with Find on that passage, with a copy-link control beside it. Arrow keys still move between rows (the row's keyboard
// handler); Enter opens the passage, not the note's top.

import { useId, type KeyboardEvent } from 'react';
import type { SearchHit } from '../../types';
import { excerptWithQueryWordsMarked } from './searchHitPassageText';
import { SearchPassageLinkButton } from './SearchPassageLinkButton';
import { SEARCH_PASSAGE_INDEX_ATTRIBUTE, SEARCH_RESULT_INDEX_ATTRIBUTE } from './useSearchResultKeyboard';

interface SearchHitPassagesProps {
  hit: SearchHit;
  query: string;
  resultIndex: number;
  tabbable: boolean;
  onOpenPassage: (resultIndex: number, passageIndex: number) => void;
  onRowKeyDown: (event: KeyboardEvent<HTMLElement>, resultIndex: number) => void;
  onFocus: (resultIndex: number) => void;
}

export function SearchHitPassages({
  hit, query, resultIndex, tabbable, onOpenPassage, onRowKeyDown, onFocus,
}: SearchHitPassagesProps) {
  const listId = useId();
  const onKeyDown = (event: KeyboardEvent<HTMLElement>, passageIndex: number) => {
    if (event.key !== 'Enter') {
      onRowKeyDown(event, resultIndex);
      return;
    }
    // Enter is handled here (not left to the synthetic click) so a held-down Enter opens once.
    event.preventDefault();
    if (!event.repeat) onOpenPassage(resultIndex, passageIndex);
  };
  return (
    <ul className="sv-passages" aria-label="Passages">
      {hit.passages.map((passage, passageIndex) => {
        const excerptId = `${listId}-${passageIndex}`;
        const isMeaning = passage.match_kind === 'meaning';
        return (
          <li key={`${passageIndex}-${passage.quote}`} className="sv-passage-row">
            <button
              type="button"
              className="sv-passage"
              tabIndex={tabbable ? 0 : -1}
              {...{ [SEARCH_RESULT_INDEX_ATTRIBUTE]: resultIndex, [SEARCH_PASSAGE_INDEX_ATTRIBUTE]: passageIndex }}
              aria-label={`Open here: ${passage.heading ?? 'passage'}`}
              aria-describedby={excerptId}
              onClick={() => onOpenPassage(resultIndex, passageIndex)}
              onKeyDown={(event) => onKeyDown(event, passageIndex)}
              onFocus={() => onFocus(resultIndex)}
            >
              {passage.heading && <span className="sv-passage__heading">{passage.heading}</span>}
              <span className="sv-passage__excerpt" id={excerptId}>
                {isMeaning ? passage.excerpt : excerptWithQueryWordsMarked(passage.excerpt, query)}
              </span>
              <span className="sv-passage__open" aria-hidden="true">Open here</span>
            </button>
            <SearchPassageLinkButton
              hit={hit}
              passage={passage}
              tabbable={tabbable}
              onRowKeyDown={(event) => onRowKeyDown(event, resultIndex)}
              onFocus={() => onFocus(resultIndex)}
            />
          </li>
        );
      })}
    </ul>
  );
}
