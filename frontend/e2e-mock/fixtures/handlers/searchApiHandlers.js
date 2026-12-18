// Settings → Local Search API. Mirrors commands/serve.rs and commands/search_api_overview.rs:
// the server starts off; the overview counts what the API gate serves; the sample search runs the
// mock's literal search over served notes and shapes hits like server/api_search_hit.rs.
import { literalSearch } from './searchHandlers.js';

const SEARCH_API_PORT = 57384;
const SEARCH_API_BASE_URL = `http://127.0.0.1:${SEARCH_API_PORT}`;
const MOCK_BEARER_TOKEN = 'e2e-mock-token';

// server/mcp_catalogue.rs, in catalogue order (descriptions shortened; the order and names are
// what the panel asserts on).
const MCP_TOOL_CATALOGUE = [
  ['search', 'Full hybrid search (exact + BM25 + vector fused with RRF). Each hit carries its matching passages (heading, excerpt, quote, and passage_range: the UTF-8 byte range of the passage in the note body) and, for imported notes, the source document.'],
  ['get_note', 'Fetch a single note by its ID.'],
  ['recent_notes', 'Most recently updated visible notes.'],
  ['core_notes', 'Notes marked as Core priority.'],
  ['notes_by_category', 'All visible notes in a category.'],
  ['related_notes', 'Notes semantically related to a note (vector neighbours).'],
  ['note_overlaps', 'Notes that repeat part of a note or that it repeats.'],
  ['duplicate_pairs', 'Likely duplicate note pairs (near-duplicates and containment), best first.'],
  ['book_outline', 'The book in reading order: chapter headings and note titles only.'],
  ['unsorted_notes', 'Newest notes not yet placed in the book (the unsorted queue).'],
].map(([name, description]) => ({ name, description }));

/** The API gate as far as mock notes model it: PIN-locked and category-hidden notes are withheld. */
function withheldReason(note) {
  if (note.pin_locked) return 'pin_locked';
  if (note.hidden_by_categories.length > 0) return 'by_category';
  return null;
}

function bookVisibility(state) {
  const notes = state.liveNotes();
  const countWithheld = (reason) => notes.filter((note) => withheldReason(note) === reason).length;
  return {
    book_name: state.book().info.name,
    served_note_count: notes.filter((note) => withheldReason(note) === null).length,
    withheld_pin_locked_count: countWithheld('pin_locked'),
    withheld_excluded_from_search_count: 0,
    withheld_by_category_count: countWithheld('by_category'),
    withheld_archived_hidden_or_trashed_count: state.trashedNoteIds.length,
  };
}

function hitSource(note) {
  const source = note.metadata.origin?.source;
  if (!source) return null;
  return {
    source_id: source.source_id, title: source.title, kind: source.kind || null,
    original_filename: source.original_filename ?? null, page_start: source.page_start ?? null, page_end: source.page_end ?? null,
  };
}

function toApiSearchHit(hit, note) {
  return {
    id: hit.note_id, title: hit.title, summary: hit.summary, first_line: hit.first_line,
    relevance: hit.score, score: hit.score, object_type: hit.object_type, categories: hit.categories,
    updated: hit.updated, passages: hit.passages, source: hitSource(note),
  };
}

// Mirrors core MAX_API_SEARCH_HIT_COUNT (server/api_search_hit.rs): n above it is clamped.
const MAX_API_SEARCH_HIT_COUNT = 100;

function sampleSearch(state, query, maxHits) {
  const servedNotes = state.liveNotes().filter((note) => withheldReason(note) === null);
  const notesById = new Map(servedNotes.map((note) => [note.id, note]));
  return literalSearch(servedNotes, query).hits.slice(0, Math.min(maxHits, MAX_API_SEARCH_HIT_COUNT)).map((hit) => toApiSearchHit(hit, notesById.get(hit.note_id)));
}

export function searchApiHandlers(state) {
  let enabled = false;
  const status = () => ({
    enabled, port: SEARCH_API_PORT, token: enabled ? MOCK_BEARER_TOKEN : null,
    rest_url: `${SEARCH_API_BASE_URL}/api`, mcp_url: `${SEARCH_API_BASE_URL}/mcp`,
  });
  return {
    search_api_status: () => status(),
    set_search_api_enabled: ({ enabled: wanted }) => { enabled = wanted; return status(); },
    regenerate_search_api_token: () => status(),
    search_api_overview: () => {
      // state.book() throws with no book open (Settings from the picker); core then sends null.
      let openBook;
      try { openBook = bookVisibility(state); } catch { openBook = null; }
      return { tools: MCP_TOOL_CATALOGUE, open_book: openBook };
    },
    search_api_sample_search: ({ query, maxHits }) => sampleSearch(state, query, maxHits),
  };
}
