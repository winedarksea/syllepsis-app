// What the export summary says: the size of the pack, then everything left out or let out of the
// book, in plain sentences.

import type { ExportPreview, LockedNoteHandling } from '../../types';
import { noteCountText } from '../../lib/noteCountText';

function countText(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

export function packSizeText({ notes, categories }: Pick<ExportPreview, 'notes' | 'categories'>): string {
  return `${noteCountText(notes)} · ${countText(categories, 'category', 'categories')}`;
}

export function packExclusionsText(
  preview: ExportPreview, lockedHandling: LockedNoteHandling, includeCommentary: boolean,
): string {
  const { locked_notes: locked, hidden_notes: hidden, commentary } = preview;
  return [
    locked > 0 && lockedHandling === 'skip' && `${countText(locked, 'locked note', 'locked notes')} skipped.`,
    hidden > 0 ? `${countText(hidden, 'hidden note stays', 'hidden notes stay')} out.` : 'Hidden notes stay out.',
    !includeCommentary
      ? 'No commentary included.'
      : commentary > 0 ? `${countText(commentary, 'comment', 'comments')} included.` : 'These notes have no commentary to include.',
  ].filter(Boolean).join(' ');
}

/** Asked before a file with readable copies of locked notes is written. */
export function readableCopiesConfirmation(lockedNotes: number, includeCommentary: boolean): string {
  const commentary = includeCommentary ? (lockedNotes === 1 ? ' and its commentary' : ' and their commentary') : '';
  return `Put readable copies of ${countText(lockedNotes, 'locked note', 'locked notes')}${commentary} in this pack? `
    + readableCopiesWarning(lockedNotes);
}

export function readableCopiesWarning(lockedNotes: number): string {
  return lockedNotes === 1
    ? 'Anyone who gets the file can read it without your PIN. The note stays locked in this book.'
    : 'Anyone who gets the file can read them without your PIN. The notes stay locked in this book.';
}
