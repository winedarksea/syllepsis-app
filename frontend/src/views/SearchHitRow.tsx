// Search result rows on the shared list-row anatomy (styles/list-row.css). A current-book hit
// opens on a single click or Enter; the Search view owns the roving focus that arrow keys move
// (see search/useSearchResultKeyboard.ts), so the row only reports its key presses and focus.

import { useId, type KeyboardEvent } from 'react';
import { Icon } from '../components/Icon';
import { formatListDate } from '../lib/formatDate';
import { formatSearchRelevancePercent } from '../lib/searchRelevance';
import { displayTitle, humanize, markdownToPlainPreview } from '../lib/utils';
import { NOTEBOX_CLASSIFICATIONS } from './noteboxOptions';
import { SEARCH_RESULT_INDEX_ATTRIBUTE } from './search/useSearchResultKeyboard';
import { searchHitTitle } from './search/searchHitTitle';
import type { CrossBookNote, SearchHit } from '../types';

const SEARCH_HIT_STAR_ICON_SIZE_PX = 16;

function scoreTooltip(hit: SearchHit): string {
  const s = hit.ranking_signals;
  return (
    `Relevance ${formatSearchRelevancePercent(hit)} | ` +
    `RRF total ${s.total.toFixed(3)} = ` +
    `exact ${s.exact.toFixed(3)} + bm25 ${s.bm25.toFixed(3)} + vector ${s.vector.toFixed(3)}` +
    (s.vector_similarity > 0 ? ` | cos ${s.vector_similarity.toFixed(3)}` : '')
  );
}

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
  onOpen: (index: number) => void;
  onKeyDown: (event: KeyboardEvent<HTMLElement>, index: number) => void;
  onFocus: (index: number) => void;
}

export function SearchHitRow({ hit, index, highlighted, tabbable, onOpen, onKeyDown, onFocus }: SearchHitRowProps) {
  const rowId = useId();
  const title = searchHitTitle(hit);
  // The snippet shows why the note matched, so it leads; the summary is the fallback.
  const preview = [hit.snippet, hit.summary]
    .map(markdownToPlainPreview)
    .find((text) => text && text !== title);
  const updatedDate = formatListDate(hit.updated);
  const stateLabels = hitStateLabels(hit);

  return (
    <li className={`list-row sv-hit-row${highlighted ? ' sv-hit-row--highlighted' : ''}`}>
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
          <span className="sv-hit-score" title={scoreTooltip(hit)}>{formatSearchRelevancePercent(hit)}</span>
          {updatedDate && <time className="list-row__date" dateTime={hit.updated}>{updatedDate}</time>}
        </span>
        {hit.categories.length > 0 && (
          <span className="list-row__meta-line sv-hit-tags" id={`${rowId}-tags`}>
            {hit.categories.map((category) => <span key={category}>#{category}</span>)}
          </span>
        )}
      </button>
    </li>
  );
}

export function CrossBookHitRow({ hit }: { hit: CrossBookNote }) {
  const title = displayTitle(hit.title, hit.summary);
  const preview = markdownToPlainPreview(hit.summary);
  return (
    <li className="list-row sv-hit-cross-book">
      <div className="sv-cross-book-body">
        <span className="list-row__heading">
          <span className="list-row__title">{title}</span>
          <span className="sv-cross-book-badge">{hit.book_name}</span>
        </span>
        {preview && preview !== title && <span className="list-row__preview">{preview}</span>}
        <span className="sv-cross-book-link-hint">
          Link syntax: <code>[{title}](book:{hit.book_name}/{hit.note_id})</code>
        </span>
      </div>
    </li>
  );
}
