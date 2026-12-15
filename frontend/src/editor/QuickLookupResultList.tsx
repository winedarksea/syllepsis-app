// The lookup's results: one group per note, holding the note's own option and one option per
// matching passage. The query box keeps focus and points at the highlighted option
// (aria-activedescendant), so option ids come from the host.

import { useEffect, useRef } from 'react';
import { markdownToPlainPreview } from '../lib/utils';
import type { SearchHit } from '../types';
import { excerptWithQueryWordsMarked, hitMatchLabel, RELATED_BY_MEANING_LABEL } from '../views/search/searchHitPassageText';
import { searchHitTitle } from '../views/search/searchHitTitle';
import type { QuickLookupOption } from './quickLookupOptions';

/** One line under the title of a note whose passages do not already say why it matched. */
function noteOptionContext(hit: SearchHit): string | null {
  if (hitMatchLabel(hit, null) === RELATED_BY_MEANING_LABEL) return RELATED_BY_MEANING_LABEL;
  return hit.passages.length > 0 ? null : markdownToPlainPreview(hit.snippet) || null;
}

function QuickLookupOptionContent({ option: { hit, passage }, query }: { option: QuickLookupOption; query: string }) {
  if (!passage) {
    const context = noteOptionContext(hit);
    return <>
      <span className="quick-lookup-result-title">{searchHitTitle(hit)}</span>
      {context && <span className="quick-lookup-result-context">{context}</span>}
    </>;
  }
  return <>
    {passage.heading && <span className="quick-lookup-passage-heading">{passage.heading}</span>}
    <span className="quick-lookup-result-context">
      {passage.match_kind === 'meaning' ? passage.excerpt : excerptWithQueryWordsMarked(passage.excerpt, query)}
    </span>
  </>;
}

interface QuickLookupResultListProps {
  id: string;
  options: QuickLookupOption[];
  highlightedIndex: number;
  optionId: (index: number) => string;
  query: string;
  onPick: (index: number) => void;
}

export function QuickLookupResultList({ id, options, highlightedIndex, optionId, query, onPick }: QuickLookupResultListProps) {
  const highlightedRef = useRef<HTMLDivElement>(null);
  // Also on return from a peek, where the list mounts with a lower option already highlighted.
  // Optional call: jsdom has no scrollIntoView.
  useEffect(() => { highlightedRef.current?.scrollIntoView?.({ block: 'nearest' }); }, [highlightedIndex, options]);

  const groups: { hit: SearchHit; indexes: number[] }[] = [];
  options.forEach(({ hit, passage }, index) => {
    if (!passage) groups.push({ hit, indexes: [] });
    groups[groups.length - 1].indexes.push(index);
  });

  return (
    <div className="quick-lookup-results" id={id} role="listbox" aria-label="Matching notes and passages">
      {groups.map(({ hit, indexes }) => (
        <div key={hit.note_id} role="group" aria-label={searchHitTitle(hit)}>
          {indexes.map((index) => {
            const highlighted = index === highlightedIndex;
            return (
              <div
                key={index}
                ref={highlighted ? highlightedRef : undefined}
                id={optionId(index)}
                role="option"
                aria-selected={highlighted}
                className={[
                  'quick-lookup-result',
                  options[index].passage && 'quick-lookup-result--passage',
                  highlighted && 'quick-lookup-result--highlighted',
                ].filter(Boolean).join(' ')}
                // The input keeps focus (and the typed query) while a row is picked with the pointer.
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => onPick(index)}
              >
                <QuickLookupOptionContent option={options[index]} query={query} />
              </div>
            );
          })}
        </div>
      ))}
    </div>
  );
}
