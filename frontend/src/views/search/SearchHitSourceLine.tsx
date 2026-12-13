// A search hit's source badge, on its own line under the row's open button (a button cannot hold
// another). Nothing renders for the writer's own notes.

import { SourceBadge } from '../../components/SourceBadge';
import type { SearchHit } from '../../types';
import './SearchHitSourceLine.css';

interface SearchHitSourceLineProps {
  hit: Pick<SearchHit, 'source'>;
  /** Only the roving-focus row's controls are in the Tab order. */
  tabbable: boolean;
}

export function SearchHitSourceLine({ hit, tabbable }: SearchHitSourceLineProps) {
  if (!hit.source) return null;
  return (
    <div className="sv-hit-source">
      <SourceBadge source={hit.source} tabbable={tabbable} />
    </div>
  );
}
