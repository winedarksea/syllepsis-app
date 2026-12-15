// Book View table of contents: chapters, each expandable into the notes directly under it. Picks
// scroll by block index: with windowing, an off-screen heading or note has no DOM element to
// `scrollIntoView`.

import { useId, type CSSProperties } from 'react';
import { Icon } from '../../components/Icon';
import { noteListTitle } from '../../lib/utils';
import type { BookTocEntry, BookTocNote } from './bookBlocks';
import './BookToc.css';

const DISCLOSURE_ICON_SIZE = 16;

interface BookTocProps {
  entries: BookTocEntry[];
  /** The chapter at the reading position, marked `aria-current="location"`. */
  currentHeadingId: string | null;
  narrowOpen: boolean;
  /** Chapters showing their notes. Kept by Book View, so Back from a note finds them still open. */
  expandedHeadingIds: ReadonlySet<string>;
  onToggleChapter: (headingId: string) => void;
  onSelectBlock: (blockIndex: number) => void;
  onSelectNote: (note: BookTocNote) => void;
}

/** A sticky side column on wide shells. Narrow shells have no room for the column, so the same
 *  list opens as a panel from the header's Contents button (`narrowOpen`) and closes on a pick. */
export function BookToc({
  entries, currentHeadingId, narrowOpen, expandedHeadingIds, onToggleChapter, onSelectBlock, onSelectNote,
}: BookTocProps) {
  return (
    <nav className={`bv-toc${narrowOpen ? ' bv-toc--narrow-open' : ''}`} aria-label="Table of contents">
      <div className="bv-toc-title">Contents</div>
      <ul>
        {entries.map((entry) => (
          <BookTocChapter
            key={entry.headingId}
            entry={entry}
            current={entry.headingId === currentHeadingId}
            expanded={expandedHeadingIds.has(entry.headingId)}
            onToggleChapter={onToggleChapter}
            onSelectBlock={onSelectBlock}
            onSelectNote={onSelectNote}
          />
        ))}
      </ul>
    </nav>
  );
}

function BookTocChapter({ entry, current, expanded, onToggleChapter, onSelectBlock, onSelectNote }: {
  entry: BookTocEntry;
  current: boolean;
  expanded: boolean;
} & Pick<BookTocProps, 'onToggleChapter' | 'onSelectBlock' | 'onSelectNote'>) {
  const notesListId = useId();
  return (
    <li className={`bv-toc-item bv-toc-h${entry.level}`} style={{ '--toc-depth': entry.depth } as CSSProperties}>
      <div className="bv-toc-row">
        <a
          href={`#${entry.headingId}`}
          aria-current={current ? 'location' : undefined}
          onClick={(event) => {
            event.preventDefault();
            onSelectBlock(entry.blockIndex);
          }}
        >
          {entry.text}
        </a>
        {entry.notes.length > 0 && (
          <button
            type="button"
            className="btn btn--ghost btn--sm btn--icon"
            aria-expanded={expanded}
            aria-controls={expanded ? notesListId : undefined}
            aria-label={`Notes in ${entry.text}`}
            title={expanded ? 'Hide notes' : 'Show notes'}
            onClick={() => onToggleChapter(entry.headingId)}
          >
            <Icon name={expanded ? 'expand_less' : 'expand_more'} size={DISCLOSURE_ICON_SIZE} />
          </button>
        )}
      </div>
      {expanded && (
        <ul id={notesListId} className="bv-toc-notes">
          {entry.notes.map((tocNote) => (
            <li key={tocNote.note.id}>
              <a
                href={`#note-${tocNote.note.id}`}
                onClick={(event) => {
                  event.preventDefault();
                  onSelectNote(tocNote);
                }}
              >
                {noteListTitle(tocNote.note)}
              </a>
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}
