// The rendered window of Search results (current-book hits or cross-book notes) and the
// sentinel that grows the window as it scrolls into view.

import { useEffect, useRef, type KeyboardEvent, type RefObject } from 'react';
import type { CrossBookNote, SearchHit } from '../../types';
import { SearchHitRow } from '../SearchHitRow';
import { CrossBookHitRow } from './CrossBookHitRow';
import { OpeningOtherBookDialog } from './OpeningOtherBookDialog';
import { useOpenInOtherBook } from './useOpenInOtherBook';
import { NO_HIGHLIGHTED_RESULT } from './useSearchResultKeyboard';

/** Share of the sentinel that must be on screen before more rows render. */
const REVEAL_SENTINEL_THRESHOLD = 0.1;

function useRevealMoreOnSentinel(total: number, visibleCount: number, onRevealMore: () => void) {
  const sentinelRef = useRef<HTMLLIElement | null>(null);
  const onRevealMoreRef = useRef(onRevealMore);
  onRevealMoreRef.current = onRevealMore;
  useEffect(() => {
    if (visibleCount >= total || !sentinelRef.current) return undefined;
    const observer = new IntersectionObserver(
      (entries) => { if (entries[0].isIntersecting) onRevealMoreRef.current(); },
      { threshold: REVEAL_SENTINEL_THRESHOLD },
    );
    observer.observe(sentinelRef.current);
    return () => observer.disconnect();
  }, [total, visibleCount]);
  return sentinelRef;
}

interface SearchHitListProps {
  hits: SearchHit[];
  visibleCount: number;
  onRevealMore: () => void;
  highlightedIndex: number;
  listRef: RefObject<HTMLUListElement | null>;
  query: string;
  passageCap: number | null;
  onOpen: (index: number) => void;
  onOpenPassage: (index: number, passageIndex: number) => void;
  onKeyDown: (event: KeyboardEvent<HTMLElement>, index: number) => void;
  onFocus: (index: number) => void;
}

export function SearchHitList({
  hits, visibleCount, onRevealMore, highlightedIndex, listRef, query, passageCap, onOpen, onOpenPassage, onKeyDown, onFocus,
}: SearchHitListProps) {
  const sentinelRef = useRevealMoreOnSentinel(hits.length, visibleCount, onRevealMore);
  // Roving focus: the highlighted row, else the first, is the list's one Tab stop.
  const tabbableIndex = highlightedIndex === NO_HIGHLIGHTED_RESULT ? 0 : highlightedIndex;
  return (
    <div className="list-row-column">
      <ul className="sv-results" aria-label="Search results" ref={listRef}>
        {hits.slice(0, visibleCount).map((hit, index) => (
          <SearchHitRow
            key={hit.note_id}
            hit={hit}
            index={index}
            highlighted={index === highlightedIndex}
            tabbable={index === tabbableIndex}
            query={query}
            passageCap={passageCap}
            onOpen={onOpen}
            onOpenPassage={onOpenPassage}
            onKeyDown={onKeyDown}
            onFocus={onFocus}
          />
        ))}
        {visibleCount < hits.length && <li ref={sentinelRef} className="sv-sentinel" aria-hidden="true" />}
      </ul>
    </div>
  );
}

interface CrossBookHitListProps {
  notes: CrossBookNote[];
  visibleCount: number;
  onRevealMore: () => void;
}

export function CrossBookHitList({ notes, visibleCount, onRevealMore }: CrossBookHitListProps) {
  const sentinelRef = useRevealMoreOnSentinel(notes.length, visibleCount, onRevealMore);
  const { openingHit, openInBook } = useOpenInOtherBook();
  return (
    <div className="list-row-column">
      <ul className="sv-results" aria-label="Results in other books">
        {notes.slice(0, visibleCount).map((note) => (
          <CrossBookHitRow
            key={`${note.book_path}/${note.note_id}`}
            hit={note}
            openDisabled={openingHit !== null}
            onOpenInBook={openInBook}
          />
        ))}
        {visibleCount < notes.length && <li ref={sentinelRef} className="sv-sentinel" aria-hidden="true" />}
      </ul>
      <OpeningOtherBookDialog openingHit={openingHit} />
    </div>
  );
}
