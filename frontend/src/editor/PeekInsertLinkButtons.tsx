// The peek's insert buttons when it was opened from the lookup: a citation for a source note, and
// a link to what was chosen there, the note or the passage on show.

import { useMemo } from 'react';
import { wholeNoteLinkExplanation } from '../lib/passageLinks';
import { passageLinkTargetInLoadedNote } from '../lib/usePassageLinkTarget';
import type { NoteDto } from '../types';
import { InsertCitationButton } from './InsertCitationButton';
import { insertLinkLabel } from './insertLinkLabel';
import type { NoteLinkToInsert } from './noteLinkInsertion';
import { linkToHit } from './quickLookupLinks';
import type { QuickLookupOption } from './quickLookupOptions';

interface PeekInsertLinkButtonsProps {
  option: QuickLookupOption;
  /** Null while loading or failed. The loaded note says whether it is PIN-locked, which the
   * link's text must not reveal, and which headings a passage link can name. */
  loadedNote: NoteDto | null;
  onInsertLink: (link: NoteLinkToInsert) => void;
}

export function PeekInsertLinkButtons({ option: { hit, passage }, loadedNote, onInsertLink }: PeekInsertLinkButtonsProps) {
  const passageTarget = useMemo(
    () => (passage && loadedNote ? passageLinkTargetInLoadedNote(passage, loadedNote) : null),
    [loadedNote, passage],
  );
  return <>
    {passageTarget?.kind === 'note' && (
      <p className="quick-lookup-link-explanation" role="status">{wholeNoteLinkExplanation(passageTarget)}</p>
    )}
    <InsertCitationButton loadedNote={loadedNote} onInsertCitation={(citationText) => onInsertLink({ linkText: citationText, noteId: hit.note_id })} />
    <button
      type="button"
      className="btn"
      disabled={!loadedNote}
      onClick={() => loadedNote && onInsertLink(linkToHit(hit, passageTarget, loadedNote.pin_locked))}
    >
      {insertLinkLabel(passageTarget)}
    </button>
  </>;
}
