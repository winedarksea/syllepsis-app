// Statistics, diagnostics, privacy overview and duplicate review: read-only views over the book.
// Counts are computed from the open book so they match what the other views show.

const POLICY_DELAY_HOURS = 24;
const EMPTY_POLICY_OVERVIEW = {
  hidden_notes: [], search_excluded_notes: [], publish_excluded_notes: [], archived_notes: [],
  locked_notes: [], pin_locked_notes: [], pending_deletion: [], hidden_categories: [],
  notes_hidden_categories: [], search_excluded_categories: [], publish_excluded_categories: [],
  unlock_delay_hours: POLICY_DELAY_HOURS, confirmation_delay_hours: POLICY_DELAY_HOURS,
};

function countBy(values) {
  const counts = {};
  for (const value of values) counts[value] = (counts[value] || 0) + 1;
  return counts;
}

export function buildBookStats(book) {
  const notes = book.notes;
  const wordCount = (note) => note.body.split(/\s+/).filter(Boolean).length;
  const sortedCount = notes.filter((note) => note.sorted).length;
  return {
    total_notes: notes.length, sorted_notes: sortedCount, unsorted_notes: notes.length - sortedCount,
    hidden_notes: 0, archived_notes: 0,
    starred_notes: notes.filter((note) => note.metadata.classification.starred).length,
    notes_by_type: countBy(notes.map((note) => note.type)),
    notes_by_category: countBy(notes.flatMap((note) => note.categories)),
    total_categories: book.categories.length, notes_with_location: 0,
    avg_word_count: notes.length ? Math.round(notes.reduce((sum, note) => sum + wordCount(note), 0) / notes.length) : 0,
    notes_with_attachments: 0, ai_generated_notes: 0,
    uncategorized_notes: notes.filter((note) => !note.categories.length).length,
    created_this_week: 0, updated_this_week: 0, overdue_tasks: 0,
    core_priority_notes: notes.filter((note) => note.metadata.classification.priority === 'core').length,
    scheduled_for_deletion: 0,
  };
}

export function insightHandlers(state) {
  return {
    book_stats: () => buildBookStats(state.book()),
    embedding_diagnostics: { duplicates: [], blind_spots: [], empty_notes: [], awaiting_embedding: [] },
    policy_overview: EMPTY_POLICY_OVERVIEW,
    duplicate_review_queue: () => state.duplicateReviewQueue,
    // Keep both: the pair leaves the queue (core persists a fingerprinted dismissal file).
    dismiss_duplicate_pair: ({ firstId, secondId }) => {
      state.duplicateReviewQueue = state.duplicateReviewQueue.filter((pair) =>
        !([pair.a_id, pair.b_id].includes(firstId) && [pair.a_id, pair.b_id].includes(secondId)));
    },
    category_hidden_note_count: 0,
    category_embedding_stats: ({ name }) => {
      const tagged = state.liveNotes().filter((note) => note.categories.includes(name)).length;
      return { total_notes: tagged, embedded_notes: tagged, has_vector: tagged > 0 };
    },
  };
}
