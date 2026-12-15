// What core does to other records when a note is PIN-locked or deleted for good. Handlers
// and scenarios go through these, so a question about a locked note never outlives the lock.
import { ulidTail } from '../../src/lib/noteLinks.ts';

const isSameNote = (leftId, rightId) => ulidTail(leftId).toLowerCase() === ulidTail(rightId).toLowerCase();

/** Adds lock and purge to the mock state, with core's rule for the open questions involved. */
export function installNoteLifecycleEffects(state) {
  /** core delete_open_questions_*: a question is about every note its sides were merged through. */
  const deleteOpenQuestionsAbout = (noteId) => {
    const isAboutNote = (side) => state.noteIdsAlongMerges(side.note_id).some((id) => isSameNote(id, noteId));
    state.openQuestions = state.openQuestions.filter((question) => !isAboutNote(question.first) && !isAboutNote(question.second));
  };

  state.setNotePinLocked = (noteId, locked) => {
    const note = state.noteById(noteId);
    if (locked) deleteOpenQuestionsAbout(noteId);
    note.pin_locked = locked;
    return note;
  };

  /** Deletes every note in the Trash for good; returns their ids. */
  state.purgeTrash = () => {
    const purgedIds = [...state.trashedNoteIds];
    for (const noteId of purgedIds) {
      deleteOpenQuestionsAbout(noteId);
      state.book().notesById.delete(noteId);
    }
    state.trashedNoteIds = [];
    return purgedIds;
  };
}
