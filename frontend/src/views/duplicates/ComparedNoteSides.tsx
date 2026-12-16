// The paired comparison: two notes' bodies side by side (stacked where there is no room for two
// columns), each with its book position and updated date, the matched passages marked in both.

import { humanize } from '../../lib/utils';
import type { NoteDto } from '../../types';
import { comparedSideMetaText, noteBodyIsReadable, type ComparedSide } from './comparedNotes';
import { noteTitleOf } from './duplicateReviewQueue';
import { PassageHighlight } from './PassageHighlight';

/** Note types whose body is prose; a table, picture or drawing has to be opened to be seen. */
const PROSE_NOTE_TYPES: ReadonlySet<NoteDto['type']> = new Set(['note', 'commentary']);

function ComparedBody({ side }: { side: ComparedSide }) {
  const { note, passages, differences } = side;
  if (!noteBodyIsReadable(note)) {
    return <p className="dr-body dr-body-empty">This note is PIN-locked. Unlock it to compare its text.</p>;
  }
  if (!PROSE_NOTE_TYPES.has(note.type)) {
    return (
      <p className="dr-body dr-body-empty">
        {note.summary || `${humanize(note.type)} note`} (open it by its title to see it)
      </p>
    );
  }
  return <PassageHighlight body={note.body} passages={passages} differences={differences} />;
}

export function ComparedNoteSides({ sides, onTitleClick }: {
  sides: readonly ComparedSide[];
  /** The title is a button; the host decides between opening the note and peeking at it. */
  onTitleClick: (note: NoteDto) => void;
}) {
  return (
    <div className="dr-sides">
      {sides.map((side) => (
        <section key={side.note.id} className="dr-side" aria-label={noteTitleOf(side.note)}>
          <header className="dr-side-header">
            <button type="button" className="dr-note-link" onClick={() => onTitleClick(side.note)}>
              {noteTitleOf(side.note)}
            </button>
            <span className="dr-chapter">{comparedSideMetaText(side)}</span>
          </header>
          <ComparedBody side={side} />
        </section>
      ))}
    </div>
  );
}
