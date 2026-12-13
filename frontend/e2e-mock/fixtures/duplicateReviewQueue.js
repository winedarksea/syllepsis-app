// A scripted Duplicate Review queue for scenarios (state.scriptDuplicateReviewQueue): `pairCount`
// distinct pairs of the open book's live notes, shaped like core's DuplicateReviewPair, best
// score first. Positions are null and overlap_candidates answers [], so each side shows its opening.

const HIGHEST_PAIR_SCORE = 0.99;
// Each later pair scores a little lower, so the queue reads best first like core's.
const PAIR_SCORE_STEP = 0.01;
const LOWEST_PAIR_SCORE = 0.5;

function reviewPairOf(aNote, bNote, score) {
  return {
    a_id: aNote.id, a_title: aNote.title, b_id: bNote.id, b_title: bNote.title,
    similarity: score, kind: 'near_duplicate', score, direction: 'mutual',
    a_position: null, b_position: null,
    // Core keeps the longer body on a mutual pair and links from the other note.
    merge_target_id: aNote.body.length >= bNote.body.length ? aNote.id : bNote.id,
    link_from_id: aNote.body.length >= bNote.body.length ? bNote.id : aNote.id,
  };
}

/** `pairCount` distinct unordered pairs: every note with its next neighbour, then the one after. */
export function buildDuplicateReviewQueue(notes, pairCount) {
  const maximumPairs = (notes.length * (notes.length - 1)) / 2;
  if (pairCount > maximumPairs) throw new Error(`mock: ${notes.length} notes make at most ${maximumPairs} pairs`);
  const queue = [];
  for (let distance = 1; queue.length < pairCount; distance += 1) {
    for (let index = 0; index + distance < notes.length && queue.length < pairCount; index += 1) {
      const score = Math.max(LOWEST_PAIR_SCORE, HIGHEST_PAIR_SCORE - queue.length * PAIR_SCORE_STEP);
      queue.push(reviewPairOf(notes[index], notes[index + distance], score));
    }
  }
  return queue;
}
