// What a note that is not in the book is called wherever its standing is shown.

import type { NoteDto } from '../types';

/** "Outside manuscript" is the state "Keep as reference" puts a note in; it is not called
 * "Reference", which is a classification any note can have. */
export function noteOutsideBookLabel(note: Pick<NoteDto, 'metadata'>): string {
  return note.metadata.lifecycle?.reference_only ? 'Outside manuscript' : 'Not in book';
}
