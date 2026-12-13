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

/**
 * Accessible name for Previous or Next. It names the pair the button moves to, so a screen reader
 * user hears where they are going before pressing. Out of range (disabled) it is just the step.
 */
export function queueStepAccessibleName(
  step: 'Previous' | 'Next',
  targetIndex: number,
  queue: DuplicateReviewPair[],
): string {
  const targetPair = queue[targetIndex];
  if (targetPair === undefined) return `${step} pair`;
  return `${step} pair, ${queuePositionLabel(targetIndex, queue.length)}: ${pairTitle(targetPair)}`;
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
  const unskipped: DuplicateReviewPair[] = [];
  const skippedWithRank: { pair: DuplicateReviewPair; rank: number }[] = [];
  for (const pair of queue) {
    const rank = skippedRank.get(pairKey(pair));
    if (rank === undefined) unskipped.push(pair);
    else skippedWithRank.push({ pair, rank });
  }
  skippedWithRank.sort((left, right) => left.rank - right.rank);
  return [...unskipped, ...skippedWithRank.map((entry) => entry.pair)];
}
