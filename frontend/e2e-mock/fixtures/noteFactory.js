// Builders for the NoteDto / CategoryListing shapes the mocked backend serves. Fixture books
// describe notes in a few words; this fills every field the frontend reads.

const MILLISECONDS_PER_DAY = 24 * 60 * 60 * 1000;
const UPDATED_DAYS_AFTER_CREATED = 3;
const FIXTURE_NOTE_HOUR_UTC = 9;
const FIXTURE_NOTE_MINUTE_UTC = 30;
const NOTE_ID_SLUG_MAX_CHARS = 24;
const NOTE_ID_SEQUENCE_DIGITS = 4;
// DateMetadata fields typed as FlexDate ({ date?, relative_to?, ... }), not bare strings.
const FLEX_DATE_FIELDS = Object.freeze(['scheduled', 'started', 'due', 'completed']);

/** `'2026-12-16'` → `{ date: '2026-12-16' }`, the absolute FlexDate form the app reads. */
export function absoluteFlexDate(isoDate) {
  return isoDate ? { date: isoDate } : undefined;
}

/** The title part of a fixture note id (core re-slugs it on rename; the ulid tail stays). */
export function noteIdTitleSlug(title) {
  return (title || 'untitled').toLowerCase().replace(/[^a-z0-9]+/g, '-').slice(0, NOTE_ID_SLUG_MAX_CHARS);
}

/** `[name, long_name, heading_level, parent]` tuples → CategoryListing objects. */
export function buildCategoryListings(categoryTuples) {
  return categoryTuples.map(([name, long_name, heading_level, parent]) => ({
    name, long_name, heading_level, parent, icon: null, hidden_in_lists: false,
  }));
}

/** ISO timestamp `dayOffset` days after the book's first fixture day. */
export function fixtureTimestamp(firstFixtureDayUtcMilliseconds, dayOffset) {
  const date = new Date(firstFixtureDayUtcMilliseconds + dayOffset * MILLISECONDS_PER_DAY);
  date.setUTCHours(FIXTURE_NOTE_HOUR_UTC, FIXTURE_NOTE_MINUTE_UTC, 0, 0);
  return date.toISOString();
}

/**
 * Returns `makeNote(title, categories, body, options)`. Each book gets its own factory so note
 * ids carry the book's prefix and stay unique when a scenario switches books.
 *
 * options: summary, kind, status, scheduled/started/due/completed (ISO date strings), kanban, priority, starred, type, sorted (default true),
 * join (PriorKind), placedAfterNoteId (prior edge to a note instead of the first category).
 */
export function createNoteFactory({ noteIdPrefix, firstFixtureDayUtcMilliseconds }) {
  let nextSequenceNumber = 0;
  return function makeNote(title, categories, body, options = {}) {
    const sequenceNumber = nextSequenceNumber++;
    const titleSlug = noteIdTitleSlug(title);
    const id = `${noteIdPrefix}-${titleSlug}-01JF${String(sequenceNumber).padStart(NOTE_ID_SEQUENCE_DIGITS, '0')}`;
    const isSorted = options.sorted !== false;
    const priorTarget = options.placedAfterNoteId
      ? { note: options.placedAfterNoteId }
      : { category: categories[0] };
    return {
      id,
      type: options.type || 'note',
      title,
      summary: options.summary || '',
      body,
      categories,
      prior: isSorted ? { target: priorTarget, kind: options.join || 'new_paragraph' } : null,
      location: null,
      asset: null,
      commentary: null,
      sorted: isSorted,
      metadata: {
        status: options.status,
        classification: {
          kind: options.kind || 'note', basis: 'none', checkability: 'none', stability: 'evolving',
          priority: options.priority || 'standard', starred: !!options.starred, stylistic_elements: [],
        },
        dates: {
          created: fixtureTimestamp(firstFixtureDayUtcMilliseconds, sequenceNumber),
          updated: fixtureTimestamp(firstFixtureDayUtcMilliseconds, sequenceNumber + UPDATED_DAYS_AFTER_CREATED),
          ...Object.fromEntries(FLEX_DATE_FIELDS.map((field) => [field, absoluteFlexDate(options[field])])),
        },
        kanban: options.kanban,
      },
      baseline_body: body,
      pin_locked: false,
      unlocked: false,
      hidden_by_categories: [],
    };
  };
}
