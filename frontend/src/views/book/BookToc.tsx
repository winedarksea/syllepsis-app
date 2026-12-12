// Book View table of contents. Picks scroll by block index: with windowing, an off-screen
// heading has no DOM element to `scrollIntoView`.

import type { CSSProperties } from 'react';
import type { BookTocEntry } from './bookBlocks';

/** A sticky side column on wide shells. Narrow shells have no room for the column, so the same
 *  list opens as a panel from the header's Contents button (`narrowOpen`) and closes on a pick. */
export function BookToc({ entries, currentHeadingId, narrowOpen, onSelectBlock }: {
  entries: BookTocEntry[];
  /** The chapter at the reading position, marked `aria-current="location"`. */
  currentHeadingId: string | null;
  narrowOpen: boolean;
  onSelectBlock: (blockIndex: number) => void;
}) {
  return (
    <nav className={`bv-toc${narrowOpen ? ' bv-toc--narrow-open' : ''}`} aria-label="Table of contents">
      <div className="bv-toc-title">Contents</div>
      <ul>
        {entries.map((entry) => (
          <li
            key={entry.headingId}
            className={`bv-toc-item bv-toc-h${entry.level}`}
            style={{ '--toc-depth': entry.depth } as CSSProperties}
          >
            <a
              href={`#${entry.headingId}`}
              aria-current={entry.headingId === currentHeadingId ? 'location' : undefined}
              onClick={(event) => {
                event.preventDefault();
                onSelectBlock(entry.blockIndex);
              }}
            >
              {entry.text}
            </a>
          </li>
        ))}
      </ul>
    </nav>
  );
}
