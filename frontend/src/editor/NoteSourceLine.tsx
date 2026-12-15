// In the note's heading, outside Details so it is always on show: which imported source this note's
// text came from, as a badge that lists everything from that source. Nothing renders for the
// writer's own notes or a locked note.

import { SourceBadge } from '../components/SourceBadge';
import { shownNoteSourceOf } from '../lib/noteSource';
import type { NoteDto } from '../types';
import './NoteSourceLine.css';

export function NoteSourceLine({ note }: { note: Pick<NoteDto, 'metadata' | 'pin_locked' | 'unlocked'> }) {
  const source = shownNoteSourceOf(note);
  if (!source) return null;
  return (
    <div className="editor-source-line">
      <SourceBadge source={source} />
    </div>
  );
}
