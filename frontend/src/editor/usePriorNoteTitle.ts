// The title of the note a placed note follows, for the property strip's "after <title>".
// Reads just that one note (get_note) after the strip has painted, instead of the whole-book
// list_note_titles: every open of a placed note runs this, and the note-switch path must stay
// free of whole-book reads (see useLazyNoteTitles).

import { useEffect, useState } from 'react';
import { api } from '../lib/api';
import { noteListTitle } from '../lib/utils';
import type { NoteDto } from '../types';

/** The note id `note` is placed after, or null when it opens a heading or is outside the book. */
export function priorNoteId(note: NoteDto): string | null {
  const target = note.prior?.target;
  return target && 'note' in target ? target.note : null;
}

/** The prior note's display title (stored title only when PIN-locked, like list rows), or null
 * until it has loaded, when the note has no prior note, or when the read failed. */
export function usePriorNoteTitle(note: NoteDto): string | null {
  const anchorNoteId = priorNoteId(note);
  const [loaded, setLoaded] = useState<{ anchorNoteId: string; title: string } | null>(null);

  useEffect(() => {
    if (!anchorNoteId) return;
    // A later anchor (the note was moved) or an unmount must not show a stale answer.
    let current = true;
    api.getNote(anchorNoteId)
      .then((anchor) => { if (current) setLoaded({ anchorNoteId, title: noteListTitle(anchor) }); })
      // Display only: an unreadable anchor leaves the strip at "In book".
      .catch(() => { if (current) setLoaded(null); });
    return () => { current = false; };
  }, [anchorNoteId]);

  return loaded && loaded.anchorNoteId === anchorNoteId ? loaded.title : null;
}
