// Search result rows on the shared list-row primitive (styles/list-row.css). A current-book hit
// selects on click (the related-notes carousel follows the selection) and opens on double-click,
// Enter, or its trailing Open button.

import { useId, type KeyboardEvent } from 'react';
import { Icon } from '../components/Icon';
import { formatListDate } from '../lib/formatDate';
import { formatSearchRelevancePercent } from '../lib/searchRelevance';
import { displayTitle, humanize, markdownToPlainPreview } from '../lib/utils';
import type { CrossBookNote, SearchResults } from '../types';

type SearchHit = SearchResults['hits'][number];

function scoreTooltip(hit: SearchHit): string {
  const s = hit.ranking_signals;
  return (
    `Relevance ${formatSearchRelevancePercent(hit)} | ` +
    `RRF total ${s.total.toFixed(3)} = ` +
    `exact ${s.exact.toFixed(3)} + bm25 ${s.bm25.toFixed(3)} + vector ${s.vector.toFixed(3)}` +
    (s.vector_similarity > 0 ? ` | cos ${s.vector_similarity.toFixed(3)}` : '')
  );
}

interface SearchHitRowProps {
  hit: SearchHit;
  selected: boolean;
  onSelect: (noteId: string) => void;
  onOpen: (noteId: string) => void;
}

export function SearchHitRow({ hit, selected, onSelect, onOpen }: SearchHitRowProps) {
  const rowId = useId();
  const title = displayTitle(hit.title, hit.summary);
  // The snippet shows why the note matched, so it leads; the summary is the fallback.
  const preview = [hit.snippet, hit.summary]
    .map(markdownToPlainPreview)
    .find((text) => text && text !== title);
  const updatedDate = formatListDate(hit.updated);
  const badges = [
    hit.archived && 'Archived',
    hit.marked_for_deletion_at && 'Trash',
    hit.status && humanize(hit.status),
    humanize(hit.classification),
    hit.object_type !== 'note' && humanize(hit.object_type),
  ].filter(Boolean).join(' · ');
  const tags = hit.categories.map((category) => `#${category}`).join(' · ');

  // Enter opens (as before the row became a button); Space still selects.
  const openOnEnter = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (event.key !== 'Enter') return;
    event.preventDefault();
    onOpen(hit.note_id);
  };

  return (
    <li className={`list-row sv-hit-row${selected ? ' selected' : ''}`}>
      <button
        type="button"
        className="list-row__body sv-hit"
        aria-pressed={selected}
        aria-labelledby={`${rowId}-title`}
        aria-describedby={[`${rowId}-meta`, preview && `${rowId}-preview`, tags && `${rowId}-tags`].filter(Boolean).join(' ')}
        onClick={() => onSelect(hit.note_id)}
        onDoubleClick={() => onOpen(hit.note_id)}
        onKeyDown={openOnEnter}
      >
        <span className="sv-hit-heading">
          <span className="list-row__title" id={`${rowId}-title`}>{title}</span>
          {hit.starred && (
            <span className="sv-hit-star">
              <Icon name="star" size={16} fill title="Starred" />
            </span>
          )}
        </span>
        <span className="list-row__meta sv-hit-meta" id={`${rowId}-meta`}>
          <span>{badges}</span>
          {updatedDate && <time dateTime={hit.updated}>{updatedDate}</time>}
          <span className="sv-hit-score" title={scoreTooltip(hit)} aria-label="Ranking score details">
            {formatSearchRelevancePercent(hit)}
          </span>
        </span>
        {preview && <span className="list-row__preview" id={`${rowId}-preview`}>{preview}</span>}
        {tags && <span className="list-row__meta sv-hit-tags" id={`${rowId}-tags`}>{tags}</span>}
      </button>
      <button
        type="button"
        className="btn btn--ghost btn--sm sv-hit-open"
        aria-label={`Open ${title}`}
        onClick={() => onOpen(hit.note_id)}
      >
        Open
      </button>
    </li>
  );
}

export function CrossBookHitRow({ hit }: { hit: CrossBookNote }) {
  const title = displayTitle(hit.title, hit.summary);
  const preview = markdownToPlainPreview(hit.summary);
  return (
    <li className="list-row sv-hit-row sv-hit-cross-book">
      <div className="sv-cross-book-body">
        <span className="sv-hit-heading">
          <span className="list-row__title">{title}</span>
          <span className="sv-cross-book-badge">{hit.book_name}</span>
        </span>
        {preview && preview !== title && <span className="list-row__preview">{preview}</span>}
        <span className="list-row__meta sv-cross-book-link-hint">
          Link syntax: <code>[{title}](book:{hit.book_name}/{hit.note_id})</code>
        </span>
      </div>
    </li>
  );
}
