// Loading two notes for a side-by-side comparison, with the passages the overlap query matched in
// both and the words that differ. Shared by Duplicate Review (a pair core found) and Compare notes
// (any two notes). Bodies come through the normal get_note path; the
// overlap result carries only byte ranges for the other note, resolved against its body on screen.

import { api } from '../../lib/api';
import { formatListDate } from '../../lib/formatDate';
import { bookPositionLabel } from '../../editor/overlapBannerText';
import type { BookPosition, NoteDto, OverlapCandidate, OverlapDirection, WordingComparison } from '../../types';
import type { HighlightedPassage } from './passageHighlightSegments';

/** Notes a comparison takes. */
export const COMPARED_NOTE_COUNT = 2;

export interface ComparedSide {
  note: NoteDto;
  /** Where the note sits: its chapter path, "not in book", … */
  positionLabel: string;
  passages: HighlightedPassage[];
  /** Words here that the other note has otherwise, or not at all. */
  differences: HighlightedPassage[];
}

export interface ComparedNotes {
  first: ComparedSide;
  second: ComparedSide;
  /** Set when the overlap query failed: the bodies still show, unmarked. */
  passagesError: string | null;
  /** How the first note overlaps the second; null when no overlap was found. */
  overlapDirection: OverlapDirection | null;
  /** How the words relate; null when that could not be told (a PIN-locked note). */
  wording: WordingComparison | null;
}

export interface ComparisonTarget {
  firstNoteId: string;
  secondNoteId: string;
}

/** The body may be shown: a locked note's stored text is ciphertext until it is unlocked. */
export function noteBodyIsReadable(note: Pick<NoteDto, 'pin_locked' | 'unlocked'>): boolean {
  return !note.pin_locked || note.unlocked === true;
}

/** "Kitchen › Wiring · Updated Dec 3". */
export function comparedSideMetaText({ note, positionLabel }: ComparedSide): string {
  const updated = formatListDate(note.metadata.dates.updated);
  return updated ? `${positionLabel} · Updated ${updated}` : positionLabel;
}

/** The overlap query lists only overlapping notes, so without a position the note itself says
 * whether it is in the book. */
function positionLabelFor(note: NoteDto, position: BookPosition | null): string {
  return position === null && note.sorted ? 'in book' : bookPositionLabel(position);
}

function comparedSides(
  firstNote: NoteDto, secondNote: NoteDto, overlap: OverlapCandidate | null, wording: WordingComparison | null,
  passagesError: string | null,
): ComparedNotes {
  const matches = overlap?.matches ?? [];
  const differences = wording?.differences ?? [];
  return {
    first: {
      note: firstNote,
      positionLabel: positionLabelFor(firstNote, overlap?.query_position ?? null),
      passages: matches.map((match) => ({ range: match.ranges[0], expectedText: match.query_text })),
      differences: differences.map((difference) => ({ range: difference.own_range })),
    },
    second: {
      note: secondNote,
      positionLabel: positionLabelFor(secondNote, overlap?.candidate_position ?? null),
      passages: matches.map((match) => ({ range: match.ranges[1] })),
      differences: differences.map((difference) => ({ range: difference.other_range })),
    },
    passagesError,
    overlapDirection: overlap?.direction ?? null,
    wording,
  };
}

/** The word comparison adds to the two bodies; without it they still show, unexplained. */
async function wordingOf(firstNoteId: string, secondNoteId: string): Promise<WordingComparison | null> {
  try {
    return await api.compareNoteWording(firstNoteId, secondNoteId);
  } catch (error) {
    console.warn('Compare notes: could not compare the wording', error);
    return null;
  }
}

export async function loadComparedNotes({ firstNoteId, secondNoteId }: ComparisonTarget): Promise<ComparedNotes> {
  const [firstNote, secondNote, wording] = await Promise.all([
    api.getNote(firstNoteId), api.getNote(secondNoteId), wordingOf(firstNoteId, secondNoteId),
  ]);
  try {
    const candidates = await api.overlapCandidates(firstNoteId);
    const overlap = candidates.find((candidate) => candidate.note_id === secondNoteId) ?? null;
    return comparedSides(firstNote, secondNote, overlap, wording, null);
  } catch (error) {
    return comparedSides(firstNote, secondNote, null, wording, String(error));
  }
}

/** The note a merge keeps, by core's rule for a review pair (app/duplicate_review.rs): the one
 * that holds the other, else the longer body. The preview names it before anything is written. */
export function mergeTargetOf({ first, second, overlapDirection }: ComparedNotes): ComparedSide {
  if (overlapDirection === 'candidate_in_query') return first;
  if (overlapDirection === 'query_in_candidate') return second;
  return first.note.body.length >= second.note.body.length ? first : second;
}
