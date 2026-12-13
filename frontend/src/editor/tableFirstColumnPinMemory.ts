// "Pin first column" per table note, kept in memory for the session only: it is a viewing choice,
// not part of the note, so it never touches the note file or syncs.

const firstColumnPinnedByNoteId = new Map<string, boolean>();

export function rememberedFirstColumnPin(noteId: string | undefined): boolean {
  return noteId ? firstColumnPinnedByNoteId.get(noteId) ?? false : false;
}

export function rememberFirstColumnPin(noteId: string | undefined, pinned: boolean) {
  if (noteId) firstColumnPinnedByNoteId.set(noteId, pinned);
}

/** Test seam: forget every remembered pin. */
export function forgetFirstColumnPins() {
  firstColumnPinnedByNoteId.clear();
}
