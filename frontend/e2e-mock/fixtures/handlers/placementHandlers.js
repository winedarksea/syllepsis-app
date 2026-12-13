// Placing notes into the book: suggestions, the Place-in-book dialog's targets and preview, and
// the commit. place_note mutates the prior edge so Notebox and Book View reflect it.
import { chapterPathOf, noteAndDescendantIds, sortedNotesInReadingOrder } from '../bookOrder.js';
import { applyNoteRemoval, planNoteRemoval, previewNoteRemoval } from '../bookRemoval.js';

const SUGGESTED_NOTE_LIMIT = 3;
const SUGGESTION_ANCHOR_OFFSET = 4;
const ANCHOR_SIMILARITY = 0.71;
const CATEGORY_SIMILARITY = 0.6;
const TARGET_EXCERPT_CHARS = 80;

const noteRef = (note) => (note ? { id: note.id, title: note.title || '(untitled)' } : null);

export function placementHandlers(state) {
  const book = () => state.book();
  const categoryNamed = (name) => book().categories.find((category) => category.name === name);

  return {
    // The first few requested notes get a suggestion; every second one has no category so the
    // "anchor only" layout is exercised too.
    placement_suggestions: ({ ids }) => {
      const ordered = sortedNotesInReadingOrder(book());
      return (ids || []).slice(0, SUGGESTED_NOTE_LIMIT).map((noteId, index) => {
        const anchor = ordered[(SUGGESTION_ANCHOR_OFFSET + index) % ordered.length];
        const anchorCategory = categoryNamed(anchor.categories[0]);
        return {
          note_id: noteId,
          anchors: [{
            note_id: anchor.id, title: anchor.title, summary: '', body_first_line: '',
            chapter_path: chapterPathOf(book(), anchor.id), similarity: ANCHOR_SIMILARITY,
          }],
          category: index % 2 === 1 || !anchorCategory ? null
            : { name: anchorCategory.name, heading: anchorCategory.long_name, similarity: CATEGORY_SIMILARITY },
        };
      });
    },
    // Like core, the note's own chain (itself and everything placed after it) is never offered:
    // anchoring a note after itself or a follower would cut it out of the reading order.
    placement_targets: ({ id }) => {
      state.noteById(id); // an unknown id is NotFound, as in core
      const ownChainIds = noteAndDescendantIds(book(), id);
      return sortedNotesInReadingOrder(book()).filter((note) => !ownChainIds.has(note.id)).map((note) => ({
        id: note.id, title: note.title, chapter_path: chapterPathOf(book(), note.id),
        excerpt: note.body.split('\n')[0].slice(0, TARGET_EXCERPT_CHARS),
      }));
    },
    preview_note_placement: ({ target }) => {
      const ordered = sortedNotesInReadingOrder(book());
      if (target.kind === 'after_note') {
        const index = ordered.findIndex((note) => note.id === target.after_id);
        const next = ordered[index + 1] ?? null;
        return {
          previous: noteRef(ordered[index]), next: noteRef(next), chapter_path: chapterPathOf(book(), target.after_id),
          newly_following: next ? [noteRef(next)] : [], shown_in_book_view: true, refusal_reason: null,
        };
      }
      const firstInChapter = ordered.find((note) => note.prior?.target?.category === target.category);
      return {
        previous: null, next: noteRef(firstInChapter), chapter_path: [categoryNamed(target.category).long_name],
        newly_following: [], shown_in_book_view: true, refusal_reason: null,
      };
    },
    place_note: ({ id, target, addCategory }) => {
      const note = state.noteById(id);
      note.sorted = true;
      note.prior = target.kind === 'after_note'
        ? { target: { note: target.after_id }, kind: target.join }
        : { target: { category: target.category }, kind: 'new_paragraph' };
      // Like core: a placed note is no longer kept as reference.
      if (note.metadata.lifecycle?.reference_only) note.metadata.lifecycle = { ...note.metadata.lifecycle, reference_only: undefined };
      if (addCategory && !note.categories.includes(addCategory)) note.categories = [...note.categories, addCategory];
      if (target.kind === 'under_category' && !note.categories.length) note.categories = [target.category];
      note.metadata.dates.updated = new Date().toISOString();
      return { note, repositioned_note_ids: [], warnings: [] };
    },
    preview_note_removal: ({ id, scope }) => previewNoteRemoval(book(), id, scope),
    remove_note_from_book: ({ id, scope }) => {
      const plan = planNoteRemoval(book(), id, scope);
      applyNoteRemoval(book().notes, plan);
      const reattachedIds = plan.reattachments.map(({ noteId }) => noteId);
      return { saved_note_ids: [...reattachedIds, ...plan.leavingIds], removed_note_ids: plan.leavingIds, warnings: [] };
    },
    add_note_category: ({ id, category }) => {
      const note = state.noteById(id);
      if (!note.categories.includes(category)) note.categories = [...note.categories, category];
      return note;
    },
    // Like core: an unusable name refuses the whole call; after that each note has its own outcome.
    bulk_add_note_category: ({ ids, category }) => {
      if (!category || /\s/.test(category)) throw new Error(`'${category}' is not a category name (names are non-empty, without spaces)`);
      const notes = (ids || []).map((noteId) => {
        let note;
        try {
          note = state.noteById(noteId);
        } catch (error) {
          return { note_id: noteId, outcome: { kind: 'failed', reason: String(error.message || error) } };
        }
        if (note.categories.includes(category)) return { note_id: noteId, outcome: { kind: 'already_tagged' }, note };
        note.categories = [...note.categories, category];
        return { note_id: noteId, outcome: { kind: 'added' }, note };
      });
      return { category, notes, warnings: [] };
    },
  };
}
