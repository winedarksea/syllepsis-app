// What comparing two notes reads: the overlap query, reduced to "one note holds all of the other's
// wording" (the mock's import repeat rule), and a merge preview that writes nothing.

import { normalizedWording, wordingComparison } from '../wordingComparison.js';

const FULL_CONTAINMENT = 1;
const utf8Length = (text) => new TextEncoder().encode(text).length;

/** The first note's whole body, found in the second, as one matched passage; null when it is not
 * there word for word. */
function wholeBodyMatch(heldBody, holdingBody) {
  const passage = heldBody.trim();
  const start = holdingBody.indexOf(passage);
  if (!passage || start < 0) return null;
  const rangeAt = (body, index) => {
    const byteStart = utf8Length(body.slice(0, index));
    return { byte_start: byteStart, byte_end: byteStart + utf8Length(passage) };
  };
  return { held: rangeAt(heldBody, heldBody.indexOf(passage)), holding: rangeAt(holdingBody, start), passage };
}

function overlapCandidates(state, noteId) {
  const query = state.noteById(noteId);
  const wording = normalizedWording(query.body);
  if (!wording) return [];
  return state.liveNotes()
    .filter((note) => note.id !== query.id && normalizedWording(note.body).includes(wording))
    .map((note) => {
      const match = wholeBodyMatch(query.body, note.body);
      return {
        note_id: note.id, title: note.title, score: FULL_CONTAINMENT,
        direction: normalizedWording(note.body) === wording ? 'mutual' : 'query_in_candidate',
        semantic_containment: 0, lexical_containment: FULL_CONTAINMENT, centroid_similarity: 0,
        matches: match
          ? [{ ranges: [match.held, match.holding], query_text: match.passage, similarity: FULL_CONTAINMENT }]
          : [],
        query_position: null, candidate_position: null,
      };
    });
}

function prepareMerge(state, { request }) {
  const target = state.noteById(request.target_note_id);
  const sources = request.source_note_ids.map((id) => state.noteById(id));
  const notes = [target, ...sources];
  return {
    target_note_id: target.id,
    source_note_ids: sources.map((note) => note.id),
    title: target.title,
    summary: target.summary,
    body: notes.map((note) => note.body.trim()).join('\n\n'),
    categories: [...new Set(notes.flatMap((note) => note.categories))],
    privacy: { flags: {}, lock: 'none', warnings: [] },
    base_content_hashes: Object.fromEntries(notes.map((note) => [note.id, `mock-${note.body.length}`])),
    successor_repoints: [],
  };
}

export function noteComparisonHandlers(state) {
  return {
    overlap_candidates: ({ id }) => overlapCandidates(state, id),
    compare_note_wording: ({ firstId, secondId }) => wordingComparison(state.noteById(firstId).body, state.noteById(secondId).body)
      ?? { relation: 'similar_wording', differences: [] },
    // The scenarios' texts stay far under core's aligned-word bound.
    compare_text_wording: ({ ownText, otherText }) => ({
      comparison: wordingComparison(ownText, otherText) ?? { relation: 'similar_wording', differences: [] },
      compared_first_words_only: null,
    }),
    prepare_merge: (args) => prepareMerge(state, args),
  };
}
