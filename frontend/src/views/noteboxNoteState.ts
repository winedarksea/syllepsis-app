// What a Notebox row needs to know about a note's standing: does it wait for a place in the book,
// may the Notebox place it, is it a task. Shared by the list's scopes, the rows and bulk actions.

import { noteOutsideBookLabel } from '../lib/noteBookStanding';
import type { NoteDto } from '../types';

/** Not in the book and not kept as reference: what To place and the sidebar badge count (core's
 * `Note::awaits_placement`). */
export function noteAwaitsPlacement(note: NoteDto): boolean {
  return !note.sorted && !note.metadata.lifecycle?.reference_only;
}

/** Where a note stands toward the book: "In book", "Outside manuscript" or "Not in book". */
export function noteBookStandingLabel(note: NoteDto): string {
  // Being in the book outranks a reference flag a placed note may still carry from an older build.
  return note.sorted ? 'In book' : noteOutsideBookLabel(note);
}

/** A locked note has no readable body to place by, and the Place dialog could not load it. */
export function notePlaceableFromNotebox(note: NoteDto): boolean {
  return !note.sorted && !note.pin_locked;
}

/** Tasks are to-do notes and any note with a workflow status (core's task membership). */
export function noteIsTask(note: NoteDto): boolean {
  return note.metadata.classification.kind === 'todo' || Boolean(note.metadata.status);
}

/** Finished work: its due date no longer matters on the row. */
export function taskIsFinished(note: NoteDto): boolean {
  return note.metadata.status === 'done' || note.metadata.status === 'cancelled';
}
