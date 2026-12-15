// Search result rows on the shared list-row anatomy (styles/list-row.css). The title opens the
// note at the top; each passage below it opens there (search/SearchHitPassages.tsx). The Search
// view owns the roving focus that arrow keys move (see search/useSearchResultKeyboard.ts), so the
// row only reports its key presses and focus.

import { useId, type KeyboardEvent } from 'react';
import { useIsCollected } from '../collected/collectedNotesStore';
import { Icon } from '../components/Icon';
import { formatListDate } from '../lib/formatDate';
import { humanize, markdownToPlainPreview } from '../lib/utils';
import { NOTEBOX_CLASSIFICATIONS } from './noteboxOptions';
import { SEARCH_RESULT_INDEX_ATTRIBUTE } from './search/useSearchResultKeyboard';
import { SEARCH_RESULT_NOTE_ID_ATTRIBUTE } from './search/useSearchResultsStability';
import { searchHitTitle } from './search/searchHitTitle';
import { SearchHitPassages } from './search/SearchHitPassages';
import { hitMatchLabel } from './search/searchHitPassageText';
import { formatSearchRelevancePercent, searchHitScoreTooltip } from './search/searchHitRelevance';
import { SearchHitLinkMenu } from './search/SearchHitLinkMenu';
import { SearchHitSourceLine } from './search/SearchHitSourceLine';
import type { SearchHit } from '../types';

const SEARCH_HIT_STAR_ICON_SIZE_PX = 16;

function hitStateLabels(hit: SearchHit): string[] {
  return [
    hit.archived ? 'Archived' : null,
    hit.marked_for_deletion_at ? 'Trash' : null,
    hit.status ? humanize(hit.status) : null,
    NOTEBOX_CLASSIFICATIONS[hit.classification],
    hit.object_type !== 'note' ? humanize(hit.object_type) : null,
  ].filter((label): label is string => Boolean(label));
}

interface SearchHitRowProps {
  hit: SearchHit;
  index: number;
  highlighted: boolean;
  /** The one row Tab reaches (roving focus). */
  tabbable: boolean;
  /** The query the results answer: its words are marked in passage excerpts. */
  query: string;
  /** The book's passages-per-hit cap (null until read): at the cap the count says "Showing". */
  passageCap: number | null;
  onOpen: (index: number) => void;
  onOpenPassage: (index: number, passageIndex: number) => void;
  onKeyDown: (event: KeyboardEvent<HTMLElement>, index: number) => void;
  onFocus: (index: number) => void;
}

export function SearchHitRow({
  hit, index, highlighted, tabbable, query, passageCap, onOpen, onOpenPassage, onKeyDown, onFocus,
}: SearchHitRowProps) {
  const rowId = useId();
  const title = searchHitTitle(hit);
  const collected = useIsCollected(hit.note_id);
  const hasPassages = hit.passages.length > 0;
  // The snippet shows why the note matched, so it leads; the summary is the fallback. Passages
  // show the same thing more precisely, so a row with passages has no snippet.
  const preview = hasPassages ? undefined : [hit.snippet, hit.summary]
    .map(markdownToPlainPreview)
    .find((text) => text && text !== title);
  const updatedDate = formatListDate(hit.updated);
  const stateLabels = hitStateLabels(hit);
  const matchLabel = hitMatchLabel(hit, passageCap);

  return (
    <li
      className={`list-row sv-hit-row${highlighted ? ' sv-hit-row--highlighted' : ''}`}
      {...{ [SEARCH_RESULT_NOTE_ID_ATTRIBUTE]: hit.note_id }}
    >
      <button
        type="button"
        className="list-row__body sv-hit"
        tabIndex={tabbable ? 0 : -1}
        {...{ [SEARCH_RESULT_INDEX_ATTRIBUTE]: index }}
        aria-labelledby={`${rowId}-title`}
        aria-describedby={[`${rowId}-meta`, preview && `${rowId}-preview`, hit.categories.length > 0 && `${rowId}-tags`].filter(Boolean).join(' ')}
        onClick={() => onOpen(index)}
        onKeyDown={(event) => onKeyDown(event, index)}
        onFocus={() => onFocus(index)}
      >
        <span className="list-row__heading">
          <span className="list-row__title" id={`${rowId}-title`}>{title}</span>
          {hit.starred && (
            <span className="sv-hit-star">
              <Icon name="star" size={SEARCH_HIT_STAR_ICON_SIZE_PX} fill title="Starred" />
            </span>
          )}
        </span>
        {preview && <span className="list-row__preview" id={`${rowId}-preview`}>{preview}</span>}
        <span className="list-row__meta-line" id={`${rowId}-meta`}>
          {stateLabels.map((label) => <span key={label}>{label}</span>)}
          <span className="sv-hit-score" title={searchHitScoreTooltip(hit)}>{formatSearchRelevancePercent(hit)}</span>
          {collected && <span className="sv-hit-collected">Collected</span>}
          {matchLabel && <span className="sv-hit-match-label">{matchLabel}</span>}
          {updatedDate && <time className="list-row__date" dateTime={hit.updated}>{updatedDate}</time>}
        </span>
        {hit.categories.length > 0 && (
          <span className="list-row__meta-line sv-hit-tags" id={`${rowId}-tags`}>
            {hit.categories.map((category) => <span key={category}>#{category}</span>)}
          </span>
        )}
      </button>
      <SearchHitLinkMenu hit={hit} query={query} tabbable={tabbable} />
      <SearchHitSourceLine hit={hit} tabbable={tabbable} />
      {hasPassages && (
        <SearchHitPassages
          hit={hit}
          query={query}
          resultIndex={index}
          tabbable={tabbable}
          onOpenPassage={onOpenPassage}
          onRowKeyDown={onKeyDown}
          onFocus={onFocus}
        />
      )}
    </li>
  );
}
