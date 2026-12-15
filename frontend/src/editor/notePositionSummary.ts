// One-line description of where a note sits in the book, for the property strip's position menu.

import { noteOutsideBookLabel } from '../lib/noteBookStanding';
import type { Category, NoteDto } from '../types';

const IN_BOOK_LABEL = 'In book';

/** "In book · after Kitchen" / "In book · opens Garden" / "Not in book" / "Outside manuscript".
 * The prior note's title loads after the strip paints, so until then (or when unreadable) it shows
 * just "In book". */
export function describeNotePosition(note: NoteDto, categories: Category[], priorNoteTitle: string | null): string {
  if (!note.prior) return noteOutsideBookLabel(note);
  const target = note.prior.target;
  if ('category' in target) {
    const category = categories.find((candidate) => candidate.name === target.category);
    return `${IN_BOOK_LABEL} · opens ${category?.long_name || target.category}`;
  }
  if (!priorNoteTitle) return IN_BOOK_LABEL;
  return `${IN_BOOK_LABEL} · after ${priorNoteTitle}`;
}
