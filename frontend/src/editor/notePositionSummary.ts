// One-line description of where a note sits in the book, for the editor's "Place in book" pill.

import { displayTitle } from '../lib/utils';
import type { Category, NoteDto, NoteTitleEntry } from '../types';

export const IN_BOOK_LABEL = 'In book';
export const NOT_IN_BOOK_LABEL = 'Not in book';

/** "In book · after Kitchen" / "In book · opens Garden" / "Not in book". Titles load lazily, so
 * an anchor not yet known shows just "In book". */
export function describeNotePosition(note: NoteDto, categories: Category[], noteTitles: NoteTitleEntry[]): string {
  if (!note.prior) return NOT_IN_BOOK_LABEL;
  const target = note.prior.target;
  if ('category' in target) {
    const category = categories.find((candidate) => candidate.name === target.category);
    return `${IN_BOOK_LABEL} · opens ${category?.long_name || target.category}`;
  }
  const anchor = noteTitles.find((entry) => entry.id === target.note);
  if (!anchor) return IN_BOOK_LABEL;
  return `${IN_BOOK_LABEL} · after ${displayTitle(anchor.title, anchor.summary, anchor.body_first_line)}`;
}
