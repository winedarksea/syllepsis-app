// Mirrors core's note-link resolution (`resolve_note_link`): a link keys on the id's ulid tail,
// never its title slug, so it survives a rename; a merged-away note answers with the note it was
// merged into. Scenarios rename and merge through these helpers on window.__E2E_MOCK_STATE.
import { ulidTail } from '../../src/lib/noteLinks.ts';
import { noteIdTitleSlug } from './noteFactory.js';

function lowercaseTail(noteId) {
  return ulidTail(noteId).toLowerCase();
}

/** Adds rename / merge / resolve to the mock state. Merged-away notes leave the live list. */
export function installNoteLinkResolution(state) {
  const mergedIntoByUlidTail = new Map();

  /** The live id for `noteRef`, following merges; null when no note answers (it was deleted). */
  state.resolveNoteLink = (noteRef) => {
    const seenTails = new Set();
    let tail = lowercaseTail(noteRef);
    while (!seenTails.has(tail)) {
      seenTails.add(tail);
      const live = state.liveNotes().find((note) => lowercaseTail(note.id) === tail);
      if (live) return live.id;
      const mergedInto = mergedIntoByUlidTail.get(tail);
      // Core answers a trashed note with itself: the caller reads its lifecycle to tell.
      if (!mergedInto) return state.trashedNoteIds.find((trashedId) => lowercaseTail(trashedId) === tail) ?? null;
      tail = lowercaseTail(mergedInto);
    }
    return null;
  };

  /** Every note id from `noteId` along its merges, itself included. */
  state.noteIdsAlongMerges = (noteId) => {
    const ids = [];
    for (let current = noteId; current && !ids.includes(current); current = mergedIntoByUlidTail.get(lowercaseTail(current))) ids.push(current);
    return ids;
  };

  state.isMergedAway = (noteId) => mergedIntoByUlidTail.has(lowercaseTail(noteId));

  /** Core's rename: a new title re-slugs the id; the ulid tail, which links key on, stays. */
  state.renameNoteKeepingUlid = (noteId, newTitle) => {
    const note = state.noteById(noteId);
    const prefix = noteId.split('-')[0];
    const renamed = { ...note, id: `${prefix}-${noteIdTitleSlug(newTitle)}-${ulidTail(noteId)}`, title: newTitle };
    const book = state.book();
    book.notes = book.notes.map((existing) => (existing.id === noteId ? renamed : existing));
    book.notesById.set(renamed.id, renamed);
    return renamed.id;
  };

  /** Core's merge: the source's text joins the target, and the source is gone from the book. */
  state.mergeNoteInto = (sourceId, targetId) => {
    const source = state.noteById(sourceId);
    const target = state.noteById(targetId);
    target.body = `${target.body}\n\n${source.body}`;
    target.baseline_body = target.body;
    const book = state.book();
    book.notes = book.notes.filter((note) => note.id !== sourceId);
    mergedIntoByUlidTail.set(lowercaseTail(sourceId), targetId);
  };
}
