// In-memory "backend" behind the mocked IPC: the tracked books, the open book and its notes.
// Handlers mutate it (save, place, trash) so later reads reflect earlier writes, the way the real
// backend would. Scenarios read the counters through window.__E2E_MOCK_STATE.
import { buildHouseNotesBook } from './books/houseNotesBook.js';
import { buildDuplicateReviewQueue } from './duplicateReviewQueue.js';
import { buildSoundLocalizationBook } from './books/soundLocalizationBook.js';
import { installNoteLifecycleEffects } from './noteLifecycleEffects.js';
import { installNoteLinkResolution } from './noteLinkResolution.js';

const FIXTURE_BOOK_BUILDERS = [buildHouseNotesBook, buildSoundLocalizationBook];

// Listed in the book picker but never openable: exercises the "Folder not found" row.
const UNAVAILABLE_TRACKED_BOOK = {
  name: 'Old Archive', path: '/Volumes/Backup/old-archive', available: false, status: 'Folder not found',
  git: { is_repository: false, branch: null },
  cloud: { active_provider: null, active_provider_display_name: null, known_provider_ids: [] },
};

export function createMockBackendState() {
  const booksByPath = new Map();
  for (const buildBook of FIXTURE_BOOK_BUILDERS) {
    const book = buildBook();
    // Every note ever served by id, including trashed ones (get_note still answers for them).
    book.notesById = new Map(book.notes.map((note) => [note.id, note]));
    book.createdNoteCount = 0;
    booksByPath.set(book.info.path, book);
  }
  let openBook = null;

  const state = {
    saveCount: 0,
    trashedNoteIds: [],
    createdNoteIds: [],
    /** Every commit_text_import request, oldest first (importHandlers.js). */
    importCommitRequests: [],
    /** Every export_pack spec and import_pack options, oldest first (packHandlers.js). */
    packExports: [],
    packImports: [],
    /** The recovery copy of a paste: `{ saved_at, source_text }` (importHandlers.js). */
    importRecoveryCopy: null,
    /** Set by a scenario to make the next commit stop part-way: `{ afterSavedCount }`. */
    importCommitFailure: null,
    /**
     * Set by a scenario (scriptNextFullSearch) to slow and re-rank the next full search:
     * `{ delayMilliseconds, reverseHitOrder }`. Text-only previews are never scripted.
     */
    nextFullSearchScript: null,

    /** Scenarios: the next full (not text-only) search answers after a delay, optionally with its
     * hits reversed, so the text-only preview shows first and the full results re-rank it. */
    scriptNextFullSearch(script) {
      state.nextFullSearchScript = script;
    },

    /** Stored open questions about two notes, hidden ones included (openQuestionHandlers.js). */
    openQuestions: [],

    /** The Duplicate Review queue; empty unless a scenario scripts one. */
    duplicateReviewQueue: [],

    /** Scenarios: fill the Duplicate Review queue with `pairCount` pairs of the open book's notes. */
    scriptDuplicateReviewQueue(pairCount) {
      state.duplicateReviewQueue = buildDuplicateReviewQueue(state.liveNotes(), pairCount);
    },

    trackedBooks() {
      return [...[...booksByPath.values()].map((book) => book.tracked), UNAVAILABLE_TRACKED_BOOK];
    },

    openBookAt(path) {
      const book = booksByPath.get(path);
      if (!book) throw new Error(`Folder not found: ${path}`);
      openBook = book;
      return book.info;
    },

    book() {
      if (!openBook) throw new Error('mock backend: no book is open');
      return openBook;
    },

    /** Live (not trashed) notes of the open book, in fixture order. */
    liveNotes() {
      return state.book().notes;
    },

    noteById(id) {
      const note = state.book().notesById.get(id);
      if (!note) throw new Error(`Note not found: ${id}`);
      return note;
    },

    isTrashed(id) {
      return state.trashedNoteIds.includes(id);
    },

    /**
     * Inserts or replaces a note in the open book, keeping its list position. A trashed note is
     * refused rather than re-inserted: a late autosave must not silently resurrect it into the
     * live lists while trashedNoteIds still names it (restore_note is the only way back).
     */
    storeNote(note) {
      if (state.isTrashed(note.id)) throw new Error(`Note is in the Trash; restore it before saving: ${note.id}`);
      const book = state.book();
      book.notesById.set(note.id, note);
      const index = book.notes.findIndex((existing) => existing.id === note.id);
      if (index >= 0) book.notes[index] = note;
      else book.notes.push(note);
      return note;
    },

    trashNote(id) {
      const book = state.book();
      book.notes = book.notes.filter((note) => note.id !== id);
      state.trashedNoteIds.push(id);
    },

    restoreNote(id) {
      const note = state.noteById(id);
      if (!state.book().notes.includes(note)) state.book().notes.push(note);
      state.trashedNoteIds = state.trashedNoteIds.filter((trashedId) => trashedId !== id);
      return note;
    },

    /** Fault names armed by scenarios (failNextWrite); each fails one mocked write, once. */
    injectedFaults: [],

    /** Scenarios: make the next mocked write that checks `faultName` throw, as a disk error would. */
    failNextWrite(faultName) {
      state.injectedFaults.push(faultName);
    },

    /** Handlers: true (and the fault is used up) when a scenario armed `faultName`. */
    consumeInjectedFault(faultName) {
      const index = state.injectedFaults.indexOf(faultName);
      if (index < 0) return false;
      state.injectedFaults.splice(index, 1);
      return true;
    },

    nextCreatedNoteId() {
      const book = state.book();
      book.createdNoteCount += 1;
      const id = `${book.info.book_id}-new-${book.createdNoteCount}`;
      state.createdNoteIds.push(id);
      return id;
    },
  };
  installNoteLinkResolution(state);
  installNoteLifecycleEffects(state);
  return state;
}
