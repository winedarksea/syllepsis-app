// Loading two notes for a side-by-side comparison, with the passages the overlap query matched in
// both. Shared by Duplicate Review (a pair core found) and Compare notes (any two notes, or a
// possible repeat and the note it repeats). Bodies come through the normal get_note path; the
// overlap result carries only byte ranges for the other note, resolved against its body on screen.

import { api } from '../../lib/api';
import { formatListDate } from '../../lib/formatDate';
import { bookPositionLabel } from '../../editor/overlapBannerText';
import type { BookPosition, NoteDto, OverlapCandidate, OverlapDirection } from '../../types';
import type { HighlightedPassage } from './passageHighlightSegments';

/** Notes a comparison takes. */
export const COMPARED_NOTE_COUNT = 2;

export interface ComparedSide {
  note: NoteDto;
  /** Where the note sits: its chapter path, "not in book", … */
  positionLabel: string;
  passages: HighlightedPassage[];
}

export interface ComparedNotes {
  first: ComparedSide;
  second: ComparedSide;
  /** Set when the overlap query failed: the bodies still show, unmarked. */
  passagesError: string | null;
  /** How the first note overlaps the second; null when no overlap was found. */
  overlapDirection: OverlapDirection | null;
}

/** Two chosen notes, or one note with whichever note its wording repeats. */
export type ComparisonTarget =
  | { kind: 'two_notes'; firstNoteId: string; secondNoteId: string }
  | { kind: 'repeat_and_match'; repeatNoteId: string };

export const NO_MATCHING_NOTE_MESSAGE =
  'The note this one repeats could not be found. It may have changed since; select any two notes to compare them.';

/** The body may be shown: a locked note's stored text is ciphertext until it is unlocked. */
export function noteBodyIsReadable(note: Pick<NoteDto, 'pin_locked' | 'unlocked'>): boolean {
  return !note.pin_locked || note.unlocked === true;
}

/** "Kitchen › Wiring · Updated Dec 3". */
export function comparedSideMetaText({ note, positionLabel }: ComparedSide): string {
  const updated = formatListDate(note.metadata.dates.updated);
  return updated ? `${positionLabel} · Updated ${updated}` : positionLabel;
}

/** The note a possible repeat repeats: the best candidate that holds its wording. `candidates`
 * are best first, so any other overlap is used only when none holds it. */
function bestMatchForRepeat(candidates: readonly OverlapCandidate[]): OverlapCandidate | null {
  return candidates.find((candidate) => candidate.direction !== 'candidate_in_query') ?? candidates[0] ?? null;
}

/** The overlap query lists only overlapping notes, so without a position the note itself says
 * whether it is in the book. */
function positionLabelFor(note: NoteDto, position: BookPosition | null): string {
  return position === null && note.sorted ? 'in book' : bookPositionLabel(position);
}

function comparedSides(
  firstNote: NoteDto, secondNote: NoteDto, overlap: OverlapCandidate | null, passagesError: string | null,
): ComparedNotes {
  const matches = overlap?.matches ?? [];
  return {
    first: {
      note: firstNote,
      positionLabel: positionLabelFor(firstNote, overlap?.query_position ?? null),
      passages: matches.map((match) => ({ range: match.ranges[0], expectedText: match.query_text })),
    },
    second: {
      note: secondNote,
      positionLabel: positionLabelFor(secondNote, overlap?.candidate_position ?? null),
      passages: matches.map((match) => ({ range: match.ranges[1] })),
    },
    passagesError,
    overlapDirection: overlap?.direction ?? null,
  };
}

async function loadTwoNotes(firstNoteId: string, secondNoteId: string): Promise<ComparedNotes> {
  const [firstNote, secondNote] = await Promise.all([api.getNote(firstNoteId), api.getNote(secondNoteId)]);
  try {
    const candidates = await api.overlapCandidates(firstNoteId);
    const overlap = candidates.find((candidate) => candidate.note_id === secondNoteId) ?? null;
    return comparedSides(firstNote, secondNote, overlap, null);
  } catch (error) {
    return comparedSides(firstNote, secondNote, null, String(error));
  }
}

async function loadRepeatAndMatch(repeatNoteId: string): Promise<ComparedNotes> {
  const match = bestMatchForRepeat(await api.overlapCandidates(repeatNoteId));
  if (!match) throw new Error(NO_MATCHING_NOTE_MESSAGE);
  const [repeatNote, matchedNote] = await Promise.all([api.getNote(repeatNoteId), api.getNote(match.note_id)]);
  return comparedSides(repeatNote, matchedNote, match, null);
}

export function loadComparedNotes(target: ComparisonTarget): Promise<ComparedNotes> {
  return target.kind === 'two_notes'
    ? loadTwoNotes(target.firstNoteId, target.secondNoteId)
    : loadRepeatAndMatch(target.repeatNoteId);
}

/** The note a merge keeps, by core's rule for a review pair (app/duplicate_review.rs): the one
 * that holds the other, else the longer body. The preview names it before anything is written. */
export function mergeTargetOf({ first, second, overlapDirection }: ComparedNotes): ComparedSide {
  if (overlapDirection === 'candidate_in_query') return first;
  if (overlapDirection === 'query_in_candidate') return second;
  return first.note.body.length >= second.note.body.length ? first : second;
}
