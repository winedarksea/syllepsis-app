// Create a note (or drawing, or imported picture) and open it in the editor with the caret in the
// body, so typing goes into the new note. Shared by the sidebar, view headers, empty states and
// the Cmd/Ctrl+N shortcut.
//
// Only one creation runs at a time: further calls while one is in flight return that same pending
// promise instead of creating another note (a double click, or Enter repeating on a focused
// button, once created several empty notes). Errors reach the caller, which shows them.

import { api } from './api';
import { useStore } from './store';
import type { ClassificationKind, NoteDto, ObjectType } from '../types';

export interface CreateNoteAndOpenEditorOptions {
  classification?: ClassificationKind;
}

const NEW_DRAWING_TITLE = 'Drawing';

let creationInFlight: Promise<NoteDto> | null = null;

function runGuardedCreation(createNote: () => Promise<NoteDto>): Promise<NoteDto> {
  if (creationInFlight) return creationInFlight;
  const bookPathAtStart = useStore.getState().book?.path ?? null;
  const creation = (async () => {
    try {
      const note = await createNote();
      // The book was closed or switched meanwhile: the note exists in the old book, but opening its
      // id now would point the editor at the wrong book.
      if ((useStore.getState().book?.path ?? null) === bookPathAtStart) {
        useStore.getState().openEditor(note.id, 'edit', { focusBody: true });
      }
      return note;
    } finally {
      creationInFlight = null;
    }
  })();
  creationInFlight = creation;
  return creation;
}

export function createNoteAndOpenEditor(
  type: ObjectType = 'note',
  options: CreateNoteAndOpenEditorOptions = {},
): Promise<NoteDto> {
  const { classification } = options;
  return runGuardedCreation(() =>
    api.createNote(type, '', undefined, classification ? { classification } : undefined));
}

export function createDrawingAndOpenEditor(): Promise<NoteDto> {
  return runGuardedCreation(() => api.createDrawing(NEW_DRAWING_TITLE));
}

/** `sourcePath` is the picked file; picking it (a dialog) is the caller's job. */
export function importImageAndOpenEditor(sourcePath: string): Promise<NoteDto> {
  return runGuardedCreation(() => api.importImageObject(sourcePath));
}

/** True while a creation started here has not settled (for disabling a button). */
export function noteCreationIsInFlight(): boolean {
  return creationInFlight !== null;
}
