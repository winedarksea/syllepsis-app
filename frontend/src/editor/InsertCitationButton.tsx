// "Insert citation" in a peek at a source note: a note link whose text names the source and its
// pages ("[Chen et al., p. 12](syllepsis://note/<id>)"), so the citation still opens the excerpt.
// Absent for the writer's own notes, and for a PIN-locked note, whose link text must stay neutral
// (see lib/noteLinkText.ts).

import { noteSourceOf, sourceCitationText } from '../lib/noteSource';
import type { NoteDto } from '../types';

interface InsertCitationButtonProps {
  /** The peeked note once loaded; null while loading. */
  loadedNote: NoteDto | null;
  onInsertCitation: (citationText: string) => void;
}

export function InsertCitationButton({ loadedNote, onInsertCitation }: InsertCitationButtonProps) {
  const source = loadedNote ? noteSourceOf(loadedNote) : null;
  if (!loadedNote || !source || loadedNote.pin_locked) return null;
  return (
    <button type="button" className="btn" onClick={() => onInsertCitation(sourceCitationText(source))}>
      Insert citation
    </button>
  );
}
