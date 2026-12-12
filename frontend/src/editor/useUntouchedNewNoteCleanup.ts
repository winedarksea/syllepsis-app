// The editor's side of discarding untouched new notes (lib/discardUntouchedNewNote).
// - Any edit in this editor keeps the note for good, even if the text is later deleted again:
//   the snapshot is dropped as soon as the editor turns dirty.
// - Leaving from inside the editor (Back, Previous/Next) awaits the discard before the next screen
//   shows, so the list it returns to never shows the discarded note.
// - Leaving any other way (opening a note elsewhere, another view, closing) unmounts the editor;
//   the discard then runs in the background.

import { useCallback, useEffect, useRef } from 'react';
import { discardNoteIfUntouchedSinceCreation } from '../lib/discardUntouchedNewNote';
import { forgetCreationSnapshot } from '../lib/newNoteCreationSnapshots';
import { useStore } from '../lib/store';

export interface UntouchedNewNoteCleanupOptions {
  noteId: string;
  dirty: boolean;
  /** True while the editor holds edits not yet on disk (including a keystroke React has not
   * rendered yet) or a save is still running. */
  editorHasUnsavedEdits: () => boolean;
}

function editorShowsNote(noteId: string): boolean {
  const { editingNoteId, view } = useStore.getState();
  return view === 'editor' && editingNoteId === noteId;
}

/** Returns `persistThenDiscardIfUntouched(persist)` for leaving from inside the editor: runs the
 * editor's own save gate, then the discard; false (from the gate) keeps the writer on the note. */
export function useUntouchedNewNoteCleanup({ noteId, dirty, editorHasUnsavedEdits }: UntouchedNewNoteCleanupOptions) {
  const editorHasUnsavedWorkRef = useRef(editorHasUnsavedEdits);
  editorHasUnsavedWorkRef.current = editorHasUnsavedEdits;

  useEffect(() => {
    if (dirty) forgetCreationSnapshot(noteId);
  }, [dirty, noteId]);

  const persistThenDiscardIfUntouched = useCallback(async (persist: () => Promise<boolean>) => {
    if (!(await persist())) return false;
    await discardNoteIfUntouchedSinceCreation({
      noteId,
      noteIsInUse: () => editorHasUnsavedWorkRef.current(),
      refreshSidebarAfterwards: false,
    });
    return true;
  }, [noteId]);

  useEffect(() => () => {
    // Still shown: a StrictMode re-mount, not a leave.
    if (editorShowsNote(noteId)) return;
    if (editorHasUnsavedWorkRef.current()) {
      // The unmount flush saves it (or, failing that, keeps the text for recovery): keep the note.
      forgetCreationSnapshot(noteId);
      return;
    }
    void discardNoteIfUntouchedSinceCreation({
      noteId,
      noteIsInUse: () => editorShowsNote(noteId),
      refreshSidebarAfterwards: true,
    });
  }, [noteId]);

  return persistThenDiscardIfUntouched;
}
