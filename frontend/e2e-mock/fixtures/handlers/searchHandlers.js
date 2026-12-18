// Search and similarity. A literal, case-insensitive matcher stands in for core's hybrid search
// so scenarios can assert which notes a query finds. Only the provenance filter (sources versus own
// notes, core's SearchFilter::passes_provenance) and the category filter are applied; other
// filters are ignored. Ranking is
// "whole phrase before single terms, title before body, more occurrences first". Passages come
// from searchPassages.js (literal only, like core without vectors).
import { literalPassages } from './searchPassages.js';

// Same window as core's search/snippet.rs.
const SNIPPET_CHARS = 200;
const SNIPPET_LEAD_CHARS = 40;
const FIRST_LINE_MAX_CHARS = 120;
const TOP_SCORE = 0.95;
const SCORE_STEP_PER_RANK = 0.05;
const MINIMUM_SCORE = 0.1;
const RELATED_NOTE_LIMIT = 5;
const RELATED_TOP_SIMILARITY = 0.82;
const RELATED_SIMILARITY_STEP = 0.06;
const PHRASE_MATCH_WEIGHT = 100;
const TITLE_MATCH_WEIGHT = 10;


function queryTerms(query) {
  return query.toLowerCase().split(/\s+/).filter(Boolean);
}

function countOccurrences(haystack, needle) {
  let count = 0;
  for (let index = haystack.indexOf(needle); index >= 0; index = haystack.indexOf(needle, index + needle.length)) count += 1;
  return count;
}

/** 0 when the note does not match; otherwise a relative strength used only for ordering. */
export function literalMatchStrength(note, query) {
  const phrase = query.trim().toLowerCase();
  if (!phrase) return 0;
  const title = note.title.toLowerCase();
  const body = note.body.toLowerCase();
  const phraseCount = countOccurrences(title, phrase) * TITLE_MATCH_WEIGHT + countOccurrences(body, phrase);
  if (phraseCount > 0) return PHRASE_MATCH_WEIGHT * phraseCount;
  const terms = queryTerms(query);
  if (!terms.every((term) => title.includes(term) || body.includes(term))) return 0;
  return terms.reduce((sum, term) => sum + countOccurrences(title, term) * TITLE_MATCH_WEIGHT + countOccurrences(body, term), 0);
}

/**
 * Plain-text window around the first match, like core's search::snippet (no markup: the row
 * renders it as text).
 */
export function literalSnippet(body, query) {
  const text = body.trim().replace(/\s+/g, ' ');
  const lowerText = text.toLowerCase();
  const termIndexes = [query.trim().toLowerCase(), ...queryTerms(query)]
    .map((needle) => lowerText.indexOf(needle))
    .filter((index) => index >= 0);
  // Title-only matches have no body position: show the start of the body.
  const matchIndex = termIndexes.length ? Math.min(...termIndexes) : 0;
  const start = Math.max(0, matchIndex - SNIPPET_LEAD_CHARS);
  const end = Math.min(text.length, start + SNIPPET_CHARS);
  return (start > 0 ? '…' : '') + text.slice(start, end) + (end < text.length ? '…' : '');
}

export function firstVisibleLine(body) {
  const line = body.split('\n').find((candidate) => candidate.trim()) ?? '';
  return line.replace(/[#*>|`_-]/g, '').trim().slice(0, FIRST_LINE_MAX_CHARS);
}

function rankScore(rank) {
  return Math.max(MINIMUM_SCORE, TOP_SCORE - rank * SCORE_STEP_PER_RANK);
}

function toSearchHit(note, query, rank) {
  const score = rankScore(rank);
  return {
    note_id: note.id, title: note.title, summary: note.summary, snippet: literalSnippet(note.body, query),
    first_line: firstVisibleLine(note.body), categories: note.categories, score,
    // Core derives relevance from the signals; the mock only needs it to fall with rank.
    relevance: score,
    ranking_signals: { exact: 1, bm25: score, vector: 0, total: score, vector_similarity: 0 },
    object_type: note.type, classification: note.metadata.classification.kind,
    updated: note.metadata.dates.updated, starred: note.metadata.classification.starred,
    body_len: [...note.body].length, status: note.metadata.status || null, archived: false,
    marked_for_deletion_at: null, passages: literalPassages(note.body, query),
    source: note.metadata.origin?.source ?? null,
  };
}

export function literalSearch(notes, query) {
  if (!query || !query.trim()) return { hits: [], facets: [] };
  const matches = notes
    .map((note) => ({ note, strength: literalMatchStrength(note, query) }))
    .filter((match) => match.strength > 0)
    .sort((left, right) => right.strength - left.strength);
  const hits = matches.map((match, rank) => toSearchHit(match.note, query, rank));
  const facetCounts = new Map();
  for (const hit of hits) for (const category of hit.categories) facetCounts.set(category, (facetCounts.get(category) || 0) + 1);
  const facets = [...facetCounts].map(([category, count]) => ({ category, count })).sort((left, right) => right.count - left.count);
  return { hits, facets };
}

/** Deterministic stand-in for vector neighbours: notes sharing a category come first. */
function relatedNotes(notes, noteId) {
  const source = notes.find((note) => note.id === noteId);
  const sharesCategory = (note) => !!source && note.categories.some((category) => source.categories.includes(category));
  return notes
    .filter((note) => note.id !== noteId)
    .sort((left, right) => Number(sharesCategory(right)) - Number(sharesCategory(left)))
    .slice(0, RELATED_NOTE_LIMIT)
    .map((note, rank) => {
      const similarity = RELATED_TOP_SIMILARITY - rank * RELATED_SIMILARITY_STEP;
      return {
        note_id: note.id, title: note.title, summary: note.summary || firstVisibleLine(note.body),
        categories: note.categories, similarity, raw_similarity: similarity, shares_category: sharesCategory(note),
      };
    });
}

/** Core's SearchFilter::passes_provenance; a filter without the fields passes every note. */
export function passesProvenanceFilter(note, filter) {
  const source = note.metadata.origin?.source ?? null;
  if (filter?.provenance === 'sources' && !source) return false;
  if (filter?.provenance === 'own_notes' && source) return false;
  if (filter?.source_id && source?.source_id !== filter.source_id) return false;
  return true;
}

/** Core's SearchFilter.categories: exact names, any one of them; empty passes every note. */
export function passesCategoryFilter(note, filter) {
  const categories = filter?.categories ?? [];
  return categories.length === 0 || note.categories.some((category) => categories.includes(category));
}

/**
 * The search command. A full search armed with state.scriptNextFullSearch waits and may reverse
 * its hits, the way the real full search can land well after the text-only preview and re-rank it.
 */
async function answerSearch(state, { query, filter, lexicalOnly }) {
  const searchable = state.liveNotes()
    .filter((note) => passesProvenanceFilter(note, filter) && passesCategoryFilter(note, filter));
  const results = literalSearch(searchable, query);
  const script = lexicalOnly ? null : state.nextFullSearchScript;
  if (!script) return results;
  state.nextFullSearchScript = null;
  await new Promise((resolve) => { setTimeout(resolve, script.delayMilliseconds); });
  return script.reverseHitOrder ? { ...results, hits: [...results.hits].reverse() } : results;
}

export function searchHandlers(state) {
  return {
    search: (args) => answerSearch(state, args),
    prepare_search: null,
    search_across_books: [],
    related_notes: ({ id }) => relatedNotes(state.liveNotes(), id),
  };
}
