// core's placement plan (app/commands/placement_plan.rs) for the mock: the note takes the new
// prior edge and keeps its own followers; after a note, that note's other followers re-point to
// the placed note. Previews apply the same plan to a copy, as core's preview does.
import { chapterPathOf, noteAndDescendantIds, priorNoteId, sortedNotesInReadingOrder } from './bookOrder.js';

const noteRef = (note) => (note ? { id: note.id, title: note.title || '(untitled)' } : null);

/** `{ newPrior, successorIdsToRepoint }`; throws core's refusal for a target it would refuse. */
export function planNotePlacement(book, noteId, target) {
  const note = book.notes.find((candidate) => candidate.id === noteId);
  if (!note) throw new Error(`Note not found: ${noteId}`);
  if (target.kind === 'under_category') {
    if (!book.categories.some((category) => category.name === target.category)) throw new Error(`Note not found: category #${target.category}`);
    return { newPrior: { target: { category: target.category }, kind: 'new_paragraph' }, successorIdsToRepoint: [] };
  }
  if (target.after_id === noteId) throw new Error('a note cannot be placed after itself');
  const anchor = book.notes.find((candidate) => candidate.id === target.after_id);
  if (!anchor) throw new Error(`Note not found: ${target.after_id}`);
  if (!anchor.sorted) throw new Error(`'${anchor.title}' is not in the book yet, so nothing can be placed after it`);
  if (noteAndDescendantIds(book, noteId).has(anchor.id)) {
    throw new Error(`cannot place '${note.title}' after '${anchor.title}': it comes before it, so the order would loop`);
  }
  const successorIdsToRepoint = book.notes
    .filter((candidate) => candidate.id !== noteId && priorNoteId(candidate) === anchor.id)
    .map((candidate) => candidate.id);
  return { newPrior: { target: { note: anchor.id }, kind: target.join }, successorIdsToRepoint };
}

/** Writes the plan into `notes` (the book's own array or a preview copy). */
export function applyNotePlacementPlan(notes, noteId, plan) {
  const note = notes.find((candidate) => candidate.id === noteId);
  note.sorted = true;
  note.prior = plan.newPrior;
  for (const successor of notes.filter((candidate) => plan.successorIdsToRepoint.includes(candidate.id))) {
    successor.prior = { ...successor.prior, target: { note: noteId } };
  }
}

const refusedPreview = (reason) => ({
  previous: null, next: null, chapter_path: [], newly_following: [], shown_in_book_view: false, refusal_reason: reason,
});

/** preview_note_placement: the plan applied to a copy, read back in reading order. */
export function previewNotePlacement(book, noteId, target) {
  let plan;
  try {
    plan = planNotePlacement(book, noteId, target);
  } catch (error) {
    return refusedPreview(String(error.message || error));
  }
  const simulatedBook = { ...book, notes: structuredClone(book.notes) };
  applyNotePlacementPlan(simulatedBook.notes, noteId, plan);
  const ordered = sortedNotesInReadingOrder(simulatedBook);
  const index = ordered.findIndex((note) => note.id === noteId);
  return {
    previous: noteRef(ordered[index - 1]),
    next: noteRef(ordered[index + 1]),
    chapter_path: chapterPathOf(simulatedBook, noteId),
    newly_following: plan.successorIdsToRepoint.map((id) => noteRef(simulatedBook.notes.find((note) => note.id === id))),
    shown_in_book_view: true,
    refusal_reason: null,
  };
}
