// "Remove from book…" as core plans it (app/commands/placement_removal.rs): the scope decides
// which notes leave, and every note outside that set that followed a leaving note re-attaches to
// the leaving chain's nearest kept predecessor, so it stays in the book instead of dangling.
import { chapterPathOf, orderedChapters, priorNoteId, sortedNotesInReadingOrder } from './bookOrder.js';

export const REMOVAL_SCOPES = Object.freeze({
  onlyThisNote: 'only_this_note',
  thisNoteAndFollowingInChapter: 'this_note_and_following_in_chapter',
});

const noteRef = (note) => ({ id: note.id, title: note.title || '(untitled)' });

/** The note and the notes after it in its chapter, in reading order. */
function restOfChapterIds(book, noteId) {
  const chapter = orderedChapters(book).find((candidate) => candidate.notes.some((note) => note.id === noteId));
  if (!chapter) throw new Error(`'${noteId}' is not shown in the Book View; remove only this note instead`);
  const start = chapter.notes.findIndex((note) => note.id === noteId);
  return chapter.notes.slice(start).map((note) => note.id);
}

/** Walks back over leaving notes to the first prior target that stays (core: bridged_prior_for_removed). */
function bridgedPriorTarget(book, leavingIds, leavingPriorId) {
  const visited = new Set();
  let current = book.notesById.get(leavingPriorId);
  while (current && leavingIds.has(current.id)) {
    if (visited.has(current.id)) throw new Error('the notes before this one loop; nothing to re-attach to');
    visited.add(current.id);
    const target = current.prior?.target;
    if (!target?.note) return target ? { ...target } : null;
    current = book.notesById.get(target.note);
  }
  return current ? { note: current.id } : null;
}

/** { leavingIds (reading order), reattachments: [{ noteId, target }] }; throws a refusal. */
export function planNoteRemoval(book, noteId, scope) {
  const note = book.notesById.get(noteId);
  if (!note) throw new Error(`Note not found: ${noteId}`);
  if (!note.sorted) throw new Error(`'${note.title}' is not in the book`);
  if (!Object.values(REMOVAL_SCOPES).includes(scope)) throw new Error(`unknown removal scope: ${scope}`);
  const leavingIdList = scope === REMOVAL_SCOPES.thisNoteAndFollowingInChapter ? restOfChapterIds(book, noteId) : [noteId];
  const leavingIds = new Set(leavingIdList);
  const reattachments = book.notes
    .filter((follower) => !leavingIds.has(follower.id) && leavingIds.has(priorNoteId(follower)))
    .map((follower) => ({ noteId: follower.id, target: bridgedPriorTarget(book, leavingIds, priorNoteId(follower)) }));
  return { leavingIds: leavingIdList, reattachments };
}

/** Applies a plan to `notes` in place (the book's own notes, or a preview's copies). */
export function applyNoteRemoval(notes, plan) {
  const reattachTargets = new Map(plan.reattachments.map(({ noteId, target }) => [noteId, target]));
  for (const note of notes) {
    if (plan.leavingIds.includes(note.id)) {
      note.prior = null;
      note.sorted = false;
    } else if (reattachTargets.has(note.id)) {
      const target = reattachTargets.get(note.id);
      if (target) note.prior = { ...note.prior, target };
      else {
        note.prior = null;
        note.sorted = false;
      }
    }
  }
}

/** NoteRemovalPreview: a refusal comes back as refusal_reason, as in core. */
export function previewNoteRemoval(book, noteId, scope) {
  let plan;
  try {
    plan = planNoteRemoval(book, noteId, scope);
  } catch (refusal) {
    return { leaving_book: [], reattached: [], hidden_reattached_note_count: 0, refusal_reason: String(refusal.message) };
  }
  const simulatedNotes = book.notes.map((note) => ({ ...note }));
  applyNoteRemoval(simulatedNotes, plan);
  const simulatedBook = { ...book, notes: simulatedNotes, notesById: new Map(simulatedNotes.map((note) => [note.id, note])) };
  const order = sortedNotesInReadingOrder(simulatedBook);
  const reattachedIds = new Set(plan.reattachments.map(({ noteId: id }) => id));
  return {
    leaving_book: plan.leavingIds.map((id) => noteRef(book.notesById.get(id))),
    reattached: order.flatMap((note, index) => (reattachedIds.has(note.id)
      ? [{ note: noteRef(note), now_after: index > 0 ? noteRef(order[index - 1]) : null, chapter_path: chapterPathOf(simulatedBook, note.id) }]
      : [])),
    hidden_reattached_note_count: 0,
    refusal_reason: null,
  };
}
