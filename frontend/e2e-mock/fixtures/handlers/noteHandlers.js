// Note reads and writes: lists, the editor's load/save cycle, rendering, workflow status, trash.
import { marked } from 'marked';
import { buildBookView, sortedNotesInReadingOrder } from '../bookOrder.js';

// Matches core's list-view preview cut (NoteDto::into_body_preview) closely enough for cards.
const LIST_BODY_PREVIEW_CHARS = 280;
const CLOZE_PATTERN = /\|\|(?:c\d+::)?([^|]+)\|\|/g;

const nowIso = () => new Date().toISOString();

/** Core's `Note::awaits_placement`: not in the book and not kept as reference. */
export function noteAwaitsPlacement(note) {
  return !note.sorted && !note.metadata.lifecycle?.reference_only;
}

function noteSummary(note) {
  return { id: note.id, title: note.title, summary: note.summary };
}

function bodyPreview(note) {
  const isPreview = note.body.length > LIST_BODY_PREVIEW_CHARS;
  return { ...note, body: isPreview ? note.body.slice(0, LIST_BODY_PREVIEW_CHARS) : note.body, body_is_preview: isPreview };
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
    list_notes: ({ bodyPreview: wantsPreview }) => (wantsPreview ? state.liveNotes().map(bodyPreview) : state.liveNotes()),
    unsorted_notes: () => state.liveNotes().filter(noteAwaitsPlacement),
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
      prior: note.prior, classification_kind: note.metadata.classification.kind,
    })),
    render_note_markdown: ({ request }) => {
      const markdown = request.markdown ?? state.noteById(request.noteId).body;
      return marked.parse(markdown.replace(CLOZE_PATTERN, '<span class="syl-cloze">$1</span>'));
    },
    list_commentary: [],
    note_sync_activity: null,

    create_note: ({ objectType, title, options }) => {
      const note = newBlankNote(state.nextCreatedNoteId(), objectType, title, options?.classification);
      return state.storeNote(note);
    },
    // Core keeps the stored prior on a plain save (the editor never moves a note) and the stored
    // "Keep as reference" flag (the editor has no control for it).
    update_note: ({ note }) => {
      const stored = state.noteById(note.id);
      const lifecycle = { ...(note.metadata.lifecycle || {}), reference_only: stored.metadata.lifecycle?.reference_only || undefined };
      const saved = {
        ...note, prior: stored.prior, sorted: stored.sorted, baseline_body: note.body,
        metadata: { ...note.metadata, lifecycle, dates: { ...note.metadata.dates, updated: nowIso() } },
      };
      // storeNote refuses a trashed note; only a save that landed is counted.
      const persisted = state.storeNote(saved);
      state.saveCount += 1;
      return persisted;
    },
    set_note_workflow_status: ({ id, status }) => {
      const note = state.noteById(id);
      note.metadata = { ...note.metadata, status: status || undefined };
      return note;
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
    restore_note: ({ id }) => {
      const note = state.restoreNote(id);
      note.metadata = { ...note.metadata, lifecycle: { ...(note.metadata.lifecycle || {}), marked_for_deletion_at: null } };
      return { ...note, restore_notice: null };
    },
  };
}
