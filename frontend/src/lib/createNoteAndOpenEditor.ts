// Create a note (or drawing, or imported picture) and open it in the editor with the caret in the
// body, so typing goes into the new note. Shared by the sidebar, view headers, empty states and
// the Cmd/Ctrl+N shortcut.
//
// Creations run one at a time, in order. A request identical to one already queued or running
// (same type and options) shares that request's promise instead of creating another note: a double click, or Enter repeating on a focused button, once created several empty notes.
// A different request (New drawing while a New note is being created) waits its turn. Errors reach
// the caller, which shows them.
//
// A creation that never settles would hold the queue; there is no timeout because the IPC calls
// behind it always settle (resolve or reject).

import { api } from './api';
import { recordCategoryCapture } from './categoryCaptures';
import { recordNewNoteCreationSnapshot } from './newNoteCreationSnapshots';
import { useStore, type BodyCaretPosition } from './store';
import type { ClassificationKind, CreateNoteOptions, NoteDto, ObjectType } from '../types';

export interface CreateNoteAndOpenEditorOptions {
  classification?: ClassificationKind;
  /** File the note under this existing category. Only for an explicit "New in …": a plain New note
   * never takes a category from the view it was started in. */
  category?: string;
  /** The note's first text, saved with the note in one write. Left as it is, it is not an edit:
   * the note is still discarded as untouched. */
  body?: string;
  title?: string;
  /** Keep the note even if the writer leaves it exactly as created (a draft made on purpose). */
  keepWhenUntouched?: boolean;
  /** Where in the body the caret goes; the end unless told. */
  caretAt?: BodyCaretPosition;
  /** The note it is started from, so a tap there never shares another note's creation. */
  linkedFromNoteId?: string;
  /** Runs once the note exists and before it opens; false keeps the writer where they are. */
  beforeOpening?: (created: NoteDto) => Promise<boolean>;
}

const NEW_DRAWING_TITLE = 'Drawing';

/** Queued or running creations by request key; an entry is removed once its creation settles. */
const pendingCreationsByRequestKey = new Map<string, Promise<NoteDto>>();
let creationQueueTail: Promise<unknown> = Promise.resolve();

function runQueuedCreation(
  requestKey: string, createNote: () => Promise<NoteDto>, caretAt: BodyCaretPosition = 'end',
  beforeOpening?: (created: NoteDto) => Promise<boolean>,
): Promise<NoteDto> {
  const pending = pendingCreationsByRequestKey.get(requestKey);
  if (pending) return pending;
  const bookPathAtRequest = useStore.getState().book?.path ?? null;
  // Starting inside `.then` turns a synchronous throw from `createNote` into a rejection, so the
  // cleanup below always runs and the key is never left holding a dead promise.
  const creation = creationQueueTail
    .catch(() => undefined)
    .then(() => createNote())
    .then(async (note) => {
      const requestedBookIsOpen = () => (useStore.getState().book?.path ?? null) === bookPathAtRequest;
      if (beforeOpening && requestedBookIsOpen() && !(await beforeOpening(note))) return note;
      // The book was closed or switched meanwhile: the note exists in the old book, but opening
      // its id now would point the editor at the wrong book.
      if (requestedBookIsOpen()) {
        useStore.getState().openEditor(note.id, 'edit', { focusBody: caretAt });
      }
      return note;
    })
    .finally(() => pendingCreationsByRequestKey.delete(requestKey));
  pendingCreationsByRequestKey.set(requestKey, creation);
  creationQueueTail = creation;
  return creation;
}

export function createNoteAndOpenEditor(
  type: ObjectType = 'note',
  options: CreateNoteAndOpenEditorOptions = {},
): Promise<NoteDto> {
  const {
    classification, category, body, title = '', keepWhenUntouched = false, caretAt, linkedFromNoteId, beforeOpening,
  } = options;
  const requestKey = `note:${JSON.stringify([
    type, classification ?? null, category ?? null, body ?? null, title, keepWhenUntouched, caretAt ?? null,
    linkedFromNoteId ?? null,
  ])}`;
  return runQueuedCreation(requestKey, async () => {
    // Everything goes with the one create call: a second write could fail and leave a stray note.
    const createOptions: CreateNoteOptions = {
      ...(classification ? { classification } : {}),
      ...(category ? { categories: [category] } : {}),
      ...(body === undefined ? {} : { body }),
    };
    const created = await api.createNote(
      type, title, undefined, Object.keys(createOptions).length > 0 ? createOptions : undefined,
    );
    // Leaving it untouched moves it to Trash (lib/discardUntouchedNewNote).
    if (!keepWhenUntouched) recordNewNoteCreationSnapshot(created);
    if (category) recordCategoryCapture(created.id, category);
    return created;
  }, caretAt, beforeOpening);
}

export function createDrawingAndOpenEditor(): Promise<NoteDto> {
  return runQueuedCreation('drawing', () => api.createDrawing(NEW_DRAWING_TITLE));
}

/** `sourcePath` is the picked file; picking it (a dialog) is the caller's job. */
export function importImageAndOpenEditor(sourcePath: string): Promise<NoteDto> {
  return runQueuedCreation(`image:${sourcePath}`, () => api.importImageObject(sourcePath));
}

/** True while a creation requested here is queued or running (for disabling a button). */
export function noteCreationIsInFlight(): boolean {
  return pendingCreationsByRequestKey.size > 0;
}
