// Queue bookkeeping for Duplicate Review: pair identity, removing acted-on pairs, the "4 of 20"
// position label, and Skip. Skip is session-only by design: it writes nothing, so a skipped pair
// is not hidden, only moved to the end of the queue until the app restarts.

import type { DuplicateReviewPair, NoteDto } from '../../types';

export function pairKey(pair: DuplicateReviewPair): string {
  return `${pair.a_id}|${pair.b_id}`;
}

export function noteTitleOf(note: NoteDto): string {
  return note.title || '(untitled)';
}

export function pairTitle(pair: DuplicateReviewPair): string {
  return `${pair.a_title || '(untitled)'} · ${pair.b_title || '(untitled)'}`;
}

/** The queue without every pair naming one of `goneNoteIds` (merged away), and without `acted`. */
export function queueAfterAction(
  queue: DuplicateReviewPair[],
  acted: DuplicateReviewPair,
  goneNoteIds: string[] = [],
): DuplicateReviewPair[] {
  return queue.filter((pair) =>
    pairKey(pair) !== pairKey(acted)
    && !goneNoteIds.includes(pair.a_id)
    && !goneNoteIds.includes(pair.b_id));
}

/** "4 of 20": the selected pair's 1-based position in the queue. */
export function queuePositionLabel(selectedIndex: number, queueLength: number): string {
  return `${selectedIndex + 1} of ${queueLength}`;
}

/** Keys of the pairs skipped this session, oldest first. Module state so it outlives the view
 * (switching away and back keeps the order) but not the app. */
let skippedPairKeysThisSession: string[] = [];

export function recordSkippedPair(pair: DuplicateReviewPair): void {
  const key = pairKey(pair);
  skippedPairKeysThisSession = [...skippedPairKeysThisSession.filter((skipped) => skipped !== key), key];
}

/** Test seam: forget every skip, as an app restart would. */
export function clearSkippedPairsForTests(): void {
  skippedPairKeysThisSession = [];
}

/** The queue with this session's skipped pairs moved to the end, in the order they were skipped;
 * the rest keep the backend's order (best first). */
export function orderSkippedPairsLast(queue: DuplicateReviewPair[]): DuplicateReviewPair[] {
  const skippedRank = new Map(skippedPairKeysThisSession.map((key, rank) => [key, rank]));
  const unskipped = queue.filter((pair) => !skippedRank.has(pairKey(pair)));
  const skipped = queue
    .filter((pair) => skippedRank.has(pairKey(pair)))
    .sort((left, right) => (skippedRank.get(pairKey(left)) ?? 0) - (skippedRank.get(pairKey(right)) ?? 0));
  return [...unskipped, ...skipped];
}
