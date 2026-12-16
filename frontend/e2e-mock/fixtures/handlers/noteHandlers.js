// Note reads and writes: lists, the editor's load/save cycle, rendering, trash. Workflow status
// changes live with the task commands (taskHandlers.js).
import { marked } from 'marked';
import { checklistSummary } from '../checklist.js';
import { NOTE_WRITE_FAULTS } from '../noteWriteFaults.js';
import { buildBookView, sortedNotesInReadingOrder } from '../bookOrder.js';
import { recordTaskFinishOrReopening } from './taskHandlers.js';

// Matches core's list-view preview cut (NoteDto::into_body_preview) closely enough for cards.
const LIST_BODY_PREVIEW_CHARS = 280;
/** core starter_template_for_classification: the body of a new note that was given none. */
const STARTER_BODY_BY_CLASSIFICATION = {
  todo: '- [ ] ',
  qa: 'question: \nanswer: \n',
  quote: '> Quote text\n\nSource: \n',
  reference: 'Author. (Year). Title. Source. URL.\n',
  code: '```text\n\n```\n',
};
const CLOZE_PATTERN = /\|\|(?:c\d+::)?([^|]+)\|\|/g;

const nowIso = () => new Date().toISOString();

/** Core's `Note::awaits_placement`: not in the book and not kept as reference. */
export function noteAwaitsPlacement(note) {
  return !note.sorted && !note.metadata.lifecycle?.reference_only;
}

/** Core's Orphan rule over the mock book: no category, and no link from another note. */
function orphanNoteIds(notes) {
  return notes
    .filter((note) => note.categories.length === 0)
    .filter((note) => !notes.some((other) => other !== note && other.body.includes(`syllepsis://note/${note.id}`)))
    .map((note) => note.id)
    .sort();
}

function noteSummary(note) {
  return { id: note.id, title: note.title, summary: note.summary };
}

function bodyPreview(note) {
  const isPreview = note.body.length > LIST_BODY_PREVIEW_CHARS;
  return {
    ...note, body: isPreview ? note.body.slice(0, LIST_BODY_PREVIEW_CHARS) : note.body, body_is_preview: isPreview,
    checklist: note.pin_locked ? null : checklistSummary(note.body),
  };
}

/** Notes tagged with a category or any of its descendants, per category name. */
function categoryNoteCounts(book) {
  const isWithin = (categoryName, ancestorName) => {
    for (let current = categoryName; current; current = book.categories.find((c) => c.name === current)?.parent ?? null)
      if (current === ancestorName) return true;
    return false;
  };
  return Object.fromEntries(book.categories.map((category) => [
    category.name,
    book.notes.filter((note) => note.categories.some((name) => isWithin(name, category.name))).length,
  ]));
}

/** Core's `categories_hiding_note`: the note's categories that hide their notes, themselves or
 * through an ancestor. */
export function categoriesHidingNote(book, note) {
  const hidesItsNotes = (name) => {
    for (let category = book.categories.find((c) => c.name === name); category;
      category = book.categories.find((c) => c.name === category.parent)) {
      if (category.hide_tagged_notes) return true;
    }
    return false;
  };
  return note.categories.filter(hidesItsNotes);
}

export function newBlankNote(id, objectType, title, classificationKind) {
  const createdAt = nowIso();
  return {
    id, type: objectType || 'note', title: title || '', summary: '', body: '', categories: [],
    prior: null, location: null, asset: null, commentary: null, sorted: false,
    metadata: {
      classification: {
        kind: classificationKind || 'note', basis: 'none', checkability: 'none', stability: 'evolving',
        priority: 'standard', starred: false, stylistic_elements: [],
      },
      dates: { created: createdAt, updated: createdAt },
    },
    baseline_body: '', pin_locked: false, unlocked: false, hidden_by_categories: [],
  };
}

export function noteHandlers(state) {
  return {
    // Category-hidden notes are listed only when asked for (Notebox ▸ Include private).
    list_notes: ({ visibility, bodyPreview: wantsPreview }) => {
      const notes = state.liveNotes().filter((note) => (
        (categoriesHidingNote(state.book(), note).length > 0) === (visibility === 'hidden')
      ));
      return wantsPreview ? notes.map(bodyPreview) : notes;
    },
    category_hidden_note_count: ({ name }) => state.liveNotes().filter((note) => (
      note.categories.includes(name) && categoriesHidingNote(state.book(), note).length > 0
    )).length,
    unsorted_notes: () => state.liveNotes().filter(noteAwaitsPlacement),
    // The mock list shows every live note, so the count covers them all (the include flags only
    // matter to core's archived and private lists).
    notebox_orphans: () => {
      const note_ids = orphanNoteIds(state.liveNotes());
      return { count: note_ids.length, note_ids };
    },
    // No open history in the mock: the filter finds nothing, with core's default threshold.
    notebox_often_opened: () => ({ note_ids: [], min_opens: 8, window_days: 30 }),
    get_note: ({ id }) => state.noteById(id),
    sidebar_summary: () => ({
      categories: state.book().categories,
      unsorted_note_count: state.liveNotes().filter(noteAwaitsPlacement).length,
      category_note_counts: categoryNoteCounts(state.book()),
    }),
    all_categories: () => state.book().categories,
    book_view: () => buildBookView(state.book()),
    book_order: () => sortedNotesInReadingOrder(state.book()).map(noteSummary),
    note_neighbors: ({ noteId }) => {
      const ordered = sortedNotesInReadingOrder(state.book());
      const index = ordered.findIndex((note) => note.id === noteId);
      if (index < 0) return { previous: null, next: null };
      return {
        previous: index > 0 ? noteSummary(ordered[index - 1]) : null,
        next: index < ordered.length - 1 ? noteSummary(ordered[index + 1]) : null,
      };
    },
    list_note_titles: () => state.liveNotes().map((note) => ({
      id: note.id, title: note.title, summary: note.summary, body_first_line: note.body.split('\n')[0],
      prior: note.prior, classification_kind: note.metadata.classification.kind, pin_locked: false,
    })),
    render_note_markdown: ({ request }) => {
      const markdown = request.markdown ?? state.noteById(request.noteId).body;
      return marked.parse(markdown.replace(CLOZE_PATTERN, '<span class="syl-cloze">$1</span>'));
    },
    resolve_note_link: ({ id }) => state.resolveNoteLink(id),
    list_commentary: [],
    note_sync_activity: null,

    // Like core, every refusal comes before anything is created.
    create_note: ({ objectType, title, inheritFrom, options }) => {
      const requestedCategories = options?.categories ?? [];
      const unknownCategory = requestedCategories.find((name) => !state.book().categories.some((category) => category.name === name));
      if (unknownCategory) throw new Error(`there is no category #${unknownCategory} in this book, so the note was not created`);
      const inheritedCategories = inheritFrom ? state.noteById(inheritFrom).categories : [];
      if (state.consumeInjectedFault(NOTE_WRITE_FAULTS.create)) throw new Error('mock: the note could not be created');
      const note = newBlankNote(state.nextCreatedNoteId(), objectType, title, options?.classification);
      const starterBody = note.type === 'note' ? STARTER_BODY_BY_CLASSIFICATION[options?.classification] : undefined;
      note.body = options?.body ?? starterBody ?? '';
      note.baseline_body = note.body;
      note.categories = [...new Set([...inheritedCategories, ...requestedCategories])];
      note.hidden_by_categories = categoriesHidingNote(state.book(), note);
      return state.storeNote(note);
    },
    // Core keeps the stored prior on a plain save (the editor never moves a note), and what the
    // backend owns: the "Keep as reference" flag and the handoff record.
    update_note: ({ note }) => {
      if (state.consumeInjectedFault(NOTE_WRITE_FAULTS.update)) throw new Error('mock: the note could not be saved');
      const stored = state.noteById(note.id);
      const lifecycle = { ...(note.metadata.lifecycle || {}), reference_only: stored.metadata.lifecycle?.reference_only || undefined };
      const saved = {
        ...note, prior: stored.prior, sorted: stored.sorted, baseline_body: note.body,
        hidden_by_categories: categoriesHidingNote(state.book(), note),
        metadata: recordTaskFinishOrReopening(stored.metadata.status, {
          ...note.metadata, lifecycle, handoff: stored.metadata.handoff, task_history: stored.metadata.task_history,
          dates: { ...note.metadata.dates, updated: nowIso() },
        }, nowIso().slice(0, 'YYYY-MM-DD'.length)),
      };
      // storeNote refuses a trashed note; only a save that landed is counted.
      const persisted = state.storeNote(saved);
      state.saveCount += 1;
      return persisted;
    },
    set_note_reference_only: ({ id, referenceOnly }) => {
      const note = state.noteById(id);
      // Like core: already at that value writes nothing (no `updated` bump).
      if (Boolean(note.metadata.lifecycle?.reference_only) === Boolean(referenceOnly)) return note;
      note.metadata = {
        ...note.metadata,
        lifecycle: { ...(note.metadata.lifecycle || {}), reference_only: referenceOnly || undefined },
        dates: { ...note.metadata.dates, updated: nowIso() },
      };
      return note;
    },
    request_deletion: ({ id }) => {
      const note = state.noteById(id);
      note.metadata = { ...note.metadata, lifecycle: { ...(note.metadata.lifecycle || {}), marked_for_deletion_at: nowIso() } };
      state.trashNote(id);
      return note;
    },
    purge_all_trash: () => ({ purged: state.purgeTrash(), unlocked: [], skipped_awaiting_confirmation_delay: [], unreadable_note_file_count: 0 }),
    set_note_pin_locked: ({ id, locked }) => state.setNotePinLocked(id, locked),
    restore_note: ({ id }) => {
      const note = state.restoreNote(id);
      note.metadata = { ...note.metadata, lifecycle: { ...(note.metadata.lifecycle || {}), marked_for_deletion_at: null } };
      return { ...note, restore_notice: null };
    },
  };
}
