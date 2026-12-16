// "New linked note" leaves a link before the new note has a name, so the link starts with stand-in
// text. Which note each parent is waiting for is remembered until the writer is back in the parent,
// where LinkedNoteReturnPlugin gives the link the note's title. Memory only: after a restart the
// link still works and keeps its stand-in text.

/** The link's text until the new note has a title or a first line. */
export const NEW_LINKED_NOTE_LINK_TEXT = 'New note';

const linkedNoteIdByParentId = new Map<string, string>();

export function rememberNewLinkedNote(parentNoteId: string, linkedNoteId: string): void {
  linkedNoteIdByParentId.set(parentNoteId, linkedNoteId);
}

export function newLinkedNoteOf(parentNoteId: string): string | null {
  return linkedNoteIdByParentId.get(parentNoteId) ?? null;
}

/** Forgets that one only: a newer linked note made meanwhile keeps waiting. */
export function forgetNewLinkedNote(parentNoteId: string, linkedNoteId: string): void {
  if (linkedNoteIdByParentId.get(parentNoteId) === linkedNoteId) linkedNoteIdByParentId.delete(parentNoteId);
}
