// Ordering of the merge source picker. The notes most likely to be duplicates of the target come
// first: passage overlap (one note largely inside the other) is the strongest signal, whole-note
// similarity next, then everything else by label so a manual search still reads predictably.

import { displayTitle } from '../lib/utils';
import type { NoteDto, OverlapCandidate, RelatedNote } from '../types';

export type MergeCandidateReason =
  | { kind: 'overlap'; score: number }
  | { kind: 'similar'; rawSimilarity: number }
  | null;

export interface RankedMergeCandidate {
  note: NoteDto;
  label: string;
  reason: MergeCandidateReason;
}

/** Per-note ranking signals for one target, keyed by note id. */
export interface MergeRankingSignals {
  overlapScoreByNoteId: Map<string, number>;
  /** `similarity` orders (category-upweighted); `raw_similarity` is what the row shows. */
  relatedByNoteId: Map<string, { similarity: number; rawSimilarity: number }>;
}

export const EMPTY_MERGE_RANKING_SIGNALS: MergeRankingSignals = {
  overlapScoreByNoteId: new Map(),
  relatedByNoteId: new Map(),
};

export function mergeRankingSignalsFrom(
  overlapCandidates: OverlapCandidate[],
  relatedNotes: RelatedNote[],
): MergeRankingSignals {
  return {
    overlapScoreByNoteId: new Map(overlapCandidates.map((candidate) => [candidate.note_id, candidate.score])),
    relatedByNoteId: new Map(relatedNotes.map((related) => [
      related.note_id,
      { similarity: related.similarity, rawSimilarity: related.raw_similarity },
    ])),
  };
}

/** The title, or for an untitled note its first non-blank body line (untitled notes are common
 * and would otherwise be indistinguishable). */
export function mergeNoteLabel(note: NoteDto): string {
  return displayTitle(note.title, undefined, note.body);
}

/** Search covers the body too: duplicates are often untitled, or titled differently. */
export function noteMatchesMergeQuery(note: NoteDto, normalizedQuery: string): boolean {
  if (!normalizedQuery) return true;
  return note.id.toLowerCase().includes(normalizedQuery)
    || note.title.toLowerCase().includes(normalizedQuery)
    || note.summary.toLowerCase().includes(normalizedQuery)
    || note.body.toLowerCase().includes(normalizedQuery);
}

const REASON_TIER = { overlap: 0, similar: 1, none: 2 } as const;

export function rankMergeCandidates(notes: NoteDto[], signals: MergeRankingSignals): RankedMergeCandidate[] {
  const ranked = notes.map((note) => {
    const overlapScore = signals.overlapScoreByNoteId.get(note.id);
    const related = signals.relatedByNoteId.get(note.id);
    const reason: MergeCandidateReason = overlapScore !== undefined
      ? { kind: 'overlap', score: overlapScore }
      : related ? { kind: 'similar', rawSimilarity: related.rawSimilarity } : null;
    const sortScore = overlapScore ?? related?.similarity ?? 0;
    return { note, label: mergeNoteLabel(note), reason, sortScore };
  });
  ranked.sort((left, right) => {
    const tierDifference = REASON_TIER[left.reason?.kind ?? 'none'] - REASON_TIER[right.reason?.kind ?? 'none'];
    if (tierDifference !== 0) return tierDifference;
    if (right.sortScore !== left.sortScore) return right.sortScore - left.sortScore;
    return left.label.localeCompare(right.label);
  });
  return ranked.map(({ note, label, reason }) => ({ note, label, reason }));
}

export function mergeCandidateReasonText(reason: MergeCandidateReason): string | null {
  if (!reason) return null;
  return reason.kind === 'overlap'
    ? `${Math.round(reason.score * 100)}% overlap`
    : `${Math.round(reason.rawSimilarity * 100)}% similar`;
}
