// After an imported excerpt's text in Read: "Add my note" and "Copy citation", then the writer's own
// notes that link here. It follows the text, set off by a rule, so what the writer thinks is at hand
// but never reads as part of the quote. Absent on the writer's own notes, and on a PIN-locked
// excerpt even while unlocked: an annotation names the source in plain text.

import { useState } from 'react';
import { DescribedErrorMessage } from '../components/DescribedErrorMessage';
import { Icon } from '../components/Icon';
import { NotePeek } from '../components/NotePeek';
import { citableNoteSourceOf } from '../lib/noteSource';
import type { NoteDto, SourceOrigin } from '../types';
import { addOwnNoteOnExcerpt, copyExcerptCitation } from './excerptAnnotation';
import type { SecondaryLoadQueue } from './useDeferredNoteSecondaryLoads';
import { useOwnNotesLinkingHere, type OwnNoteLinkingHere } from './useOwnNotesLinkingHere';
import './ExcerptAnnotations.css';

const ACTION_ICON_SIZE_PX = 18;

interface ExcerptAnnotationsProps {
  note: NoteDto;
  /** The editor's deferred-load queue; null until the excerpt's text is on screen. */
  secondaryLoadQueue: SecondaryLoadQueue | null;
}

export function ExcerptAnnotations({ note, secondaryLoadQueue }: ExcerptAnnotationsProps) {
  const source = citableNoteSourceOf(note);
  if (!source) return null;
  return <AnnotationsOfExcerpt excerpt={note} source={source} secondaryLoadQueue={secondaryLoadQueue} />;
}

function AnnotationsOfExcerpt({ excerpt, source, secondaryLoadQueue }: {
  excerpt: NoteDto; source: SourceOrigin; secondaryLoadQueue: SecondaryLoadQueue | null;
}) {
  const { load, showMore } = useOwnNotesLinkingHere(excerpt.id, secondaryLoadQueue);
  const [peekedNote, setPeekedNote] = useState<OwnNoteLinkingHere | null>(null);
  return (
    <section className="excerpt-annotations" aria-label="My notes on this excerpt">
      <div className="excerpt-annotations__actions">
        <button type="button" className="btn" onClick={() => { void addOwnNoteOnExcerpt(excerpt, source); }}>
          <Icon name="add" size={ACTION_ICON_SIZE_PX} />
          Add my note
        </button>
        <button type="button" className="btn" onClick={() => { void copyExcerptCitation(excerpt, source); }}>
          <Icon name="format_quote" size={ACTION_ICON_SIZE_PX} />
          Copy citation
        </button>
      </div>
      {load.status === 'failed' && <DescribedErrorMessage error={load.error} prefix="Could not list your notes on this excerpt: " />}
      {load.status === 'loaded' && load.ownNotes.length > 0 && <>
        <h2 className="excerpt-annotations__heading">
          My notes · {load.ownNotes.length}{load.uncheckedBacklinks.length > 0 && '+'} linked {load.ownNotes.length === 1 ? 'idea' : 'ideas'}
        </h2>
        <ul className="excerpt-annotations__list">
          {load.ownNotes.map((ownNote) => (
            <li key={ownNote.note_id} className="list-row">
              <button type="button" className="list-row__body" aria-haspopup="dialog" onClick={() => setPeekedNote(ownNote)}>
                {!ownNote.untitled && <span className="list-row__title">{ownNote.title}</span>}
                <span className="list-row__preview">{ownNote.excerpt || ownNote.title}</span>
              </button>
            </li>
          ))}
        </ul>
        {load.uncheckedBacklinks.length > 0 && (
          <button type="button" className="btn" onClick={() => { void showMore(); }}>Show more</button>
        )}
      </>}
      {peekedNote && (
        <NotePeek noteId={peekedNote.note_id} fallbackTitle={peekedNote.title} onClose={() => setPeekedNote(null)} />
      )}
    </section>
  );
}
