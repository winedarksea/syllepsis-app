// Where a link to one matching passage may point: its section, or the whole note when the section
// cannot be named safely. The rule behind Search's per-passage copy control, the ⌘K lookup and
// its peek, so every route decides alike.
//
// A repeated heading never gets a section link. The shared slug rule does tell repeats apart
// (`setup`, `setup-2`), but by position: removing or adding an earlier "Setup" silently moves the
// link to another section, and a heading titled "Setup 2" takes the same slug as a second "Setup".
// A unique heading fails loudly instead: once renamed, following the link opens the note at the
// top and says the heading is gone (noteHeadingJump).

import type { SearchHitPassage } from '../types';
import { headingSlug } from './noteLinks';

/** Why a passage's link goes to the note rather than to its section. */
export type WholeNoteLinkReason = 'no-heading' | 'repeated-heading' | 'heading-gone' | 'pin-locked' | 'note-unreadable';

export type PassageLinkTarget =
  | { kind: 'section'; heading: string; headingSlug: string }
  | { kind: 'note'; heading: string | null; reason: WholeNoteLinkReason };

/** A heading of the note as a reader sees it, with its unique slug (`noteOutlineHeadings`). */
export interface LinkableHeading {
  text: string;
  slug: string;
}

/** Separates the note title from the heading in a passage link's text. */
const PASSAGE_LINK_TEXT_SEPARATOR = ' › ';

export function sectionLinkText(noteLabel: string, heading: string): string {
  return `${noteLabel}${PASSAGE_LINK_TEXT_SEPARATOR}${heading}`;
}

/** What the search hit alone tells. A `section` answer is provisional: the hit does not say
 * whether the heading repeats further down, so the note's headings must confirm it. */
export function passageLinkTargetFromHit(passage: SearchHitPassage): PassageLinkTarget {
  const { heading, heading_slug: slug } = passage;
  if (!heading?.trim() || !slug) return { kind: 'note', heading: null, reason: 'no-heading' };
  // A numbered slug means an earlier heading already took the plain one.
  if (slug !== headingSlug(heading)) return { kind: 'note', heading, reason: 'repeated-heading' };
  return { kind: 'section', heading, headingSlug: slug };
}

/** The target once the note's current headings are known. */
export function passageLinkTargetInNote(
  passage: SearchHitPassage, noteHeadings: readonly LinkableHeading[],
): PassageLinkTarget {
  const fromHit = passageLinkTargetFromHit(passage);
  if (fromHit.kind === 'note') return fromHit;
  const { heading, headingSlug: wantedSlug } = fromHit;
  const claimingHeadings = noteHeadings.filter(
    (candidate) => candidate.slug === wantedSlug || headingSlug(candidate.text) === wantedSlug,
  );
  if (claimingHeadings.length === 0) return { kind: 'note', heading, reason: 'heading-gone' };
  if (claimingHeadings.length > 1) return { kind: 'note', heading, reason: 'repeated-heading' };
  return fromHit;
}

/** One sentence telling the writer why the link goes to the note. */
export function wholeNoteLinkExplanation({ heading, reason }: Extract<PassageLinkTarget, { kind: 'note' }>): string {
  switch (reason) {
    case 'no-heading': return 'This passage is not under a heading, so its link opens the whole note.';
    case 'repeated-heading': return `“${heading}” is a heading more than once in this note, so the link opens the whole note.`;
    case 'heading-gone': return `“${heading}” is no longer a heading in this note, so the link opens the whole note.`;
    case 'pin-locked': return 'This note is PIN-locked, so the link opens the whole note.';
    case 'note-unreadable': return 'This note’s headings could not be checked, so the link opens the whole note.';
  }
}
