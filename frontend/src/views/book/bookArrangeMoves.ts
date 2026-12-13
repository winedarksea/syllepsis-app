// Arrange's writes. Every move and every undo is checked first with the read-only placement
// preview: a placement is written only when the backend's own simulation shows the neighbours the
// writer asked for, so Arrange never reorders more of the book than it said it would.

import { api } from '../../lib/api';
import { noteStructureMayHaveChanged } from '../../lib/bookOrderStore';
import { describeError } from '../../lib/describeError';
import { placementApi } from '../../lib/placementApi';
import type { PlaceNoteResult, PlacementPreview } from '../../types/placement';
import {
  bookNoteOrder, buildArrangeSections, ordersEqual, planAdjacentSwap, previewMatchesCandidate,
  type AdjacentSwap, type ArrangePlacementCandidate, type RecordedNotePosition,
} from './bookArrangeModel';

export const ARRANGE_MESSAGES = {
  noSingleStepMove: 'This move would also shift other notes, so Arrange will not make it. Use Move… to choose a place and check its preview.',
  orderChangedSinceMove: 'The book changed since that move, so it was not undone.',
  undoNotExact: 'That move cannot be undone exactly. Use Move… to put the note back.',
  undone: 'Move undone.',
} as const;

export type VerifiedPlacement =
  | { kind: 'ready'; candidate: ArrangePlacementCandidate; preview: PlacementPreview }
  | { kind: 'refused'; reason: string };

/** The first candidate whose preview shows exactly its expected neighbours. A failed preview
 *  request is a refusal too: nothing is written on a guess. When the backend itself refused every
 *  candidate (a locked note, say), its reasons are what the writer needs, not `noFitReason`. A
 *  candidate that merely lands elsewhere keeps `noFitReason`: a loop refusal from the other
 *  candidate is expected there and would only mislead. */
export async function findVerifiedPlacement(
  candidates: readonly ArrangePlacementCandidate[], noFitReason: string,
): Promise<VerifiedPlacement> {
  const backendRefusalReasons: string[] = [];
  for (const candidate of candidates) {
    let preview: PlacementPreview;
    try {
      preview = await placementApi.previewNotePlacement(candidate.noteId, candidate.target, null);
    } catch (error) {
      return { kind: 'refused', reason: describeError(error).summary };
    }
    if (previewMatchesCandidate(preview, candidate)) return { kind: 'ready', candidate, preview };
    if (preview.refusal_reason) backendRefusalReasons.push(preview.refusal_reason);
  }
  const everyCandidateRefusedByBackend = candidates.length > 0 && backendRefusalReasons.length === candidates.length;
  return {
    kind: 'refused',
    reason: everyCandidateRefusedByBackend ? [...new Set(backendRefusalReasons)].join(' ') : noFitReason,
  };
}

/** Arrange works from Book View, where no editor holds the note, so the note on disk is placed. */
export async function writeArrangePlacement(candidate: ArrangePlacementCandidate): Promise<PlaceNoteResult> {
  try {
    return await placementApi.placeNote(candidate.noteId, candidate.target, null);
  } finally {
    // Even a failed write may have moved some followers; Prev/Next must re-read the order.
    noteStructureMayHaveChanged();
  }
}

/** Read the book order now (for an undo that may run after Book View has closed). */
async function currentBookOrderSections() {
  return buildArrangeSections(await api.bookView());
}

export type ArrangeUndoOutcome = { kind: 'undone' } | { kind: 'refused'; reason: string };

/** Undo a swap: swap the pair back, but only while they still stand next to each other in the
 *  order the move left them in, and only via a placement whose preview restores it. */
export async function undoAdjacentSwap(swap: AdjacentSwap): Promise<ArrangeUndoOutcome> {
  const sections = await currentBookOrderSections();
  const reverse = planAdjacentSwap(sections, swap.secondId, swap.firstId);
  if (!reverse) return { kind: 'refused', reason: ARRANGE_MESSAGES.orderChangedSinceMove };
  const verified = await findVerifiedPlacement(reverse.candidates, ARRANGE_MESSAGES.undoNotExact);
  if (verified.kind === 'refused') return verified;
  await writeArrangePlacement(verified.candidate);
  return { kind: 'undone' };
}

/** Undo a Move…: put the note back between its old neighbours. */
export async function undoRecordedMove(position: RecordedNotePosition): Promise<ArrangeUndoOutcome> {
  const verified = await findVerifiedPlacement(position.candidates, ARRANGE_MESSAGES.undoNotExact);
  if (verified.kind === 'refused') return verified;
  await writeArrangePlacement(verified.candidate);
  return { kind: 'undone' };
}

/** After a write: whether the book order is the one the move promised. */
export function bookOrderMatches(sections: ReturnType<typeof buildArrangeSections>, expectedOrder: readonly string[]): boolean {
  return ordersEqual(bookNoteOrder(sections), expectedOrder);
}
