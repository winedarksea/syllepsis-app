// Which section of each note a question points to, so its links land on the passage in dispute
// rather than the top of a long note. Follows the passage-link rule (lib/passageLinks): a heading
// that repeats in the note is never linked, because its slug depends on its position.

import { noteOutlineHeadings } from '../../editor/rail/noteOutline';
import { headingSlug } from '../../lib/noteLinks';
import { noteBodyIsReadable, type ComparedSide } from '../duplicates/comparedNotes';
import { mergedMatchSpans } from '../duplicates/passageHighlightSegments';

export interface QuestionSection {
  text: string;
  slug: string;
}

/** The note's headings a question may point to, in order. */
export function linkableSections(side: ComparedSide): QuestionSection[] {
  if (!noteBodyIsReadable(side.note)) return [];
  const headings = noteOutlineHeadings(side.note.body);
  const timesUsed = new Map<string, number>();
  for (const heading of headings) {
    const plainSlug = headingSlug(heading.text);
    timesUsed.set(plainSlug, (timesUsed.get(plainSlug) ?? 0) + 1);
  }
  return headings
    .filter((heading) => heading.slug === headingSlug(heading.text) && timesUsed.get(heading.slug) === 1)
    .map(({ text, slug }) => ({ text, slug }));
}

/** The section the first matched passage sits in, or null (no match, no heading above it, or a
 * heading that cannot be linked safely). */
export function sectionOfFirstMatch(side: ComparedSide, sections: readonly QuestionSection[]): string | null {
  if (sections.length === 0) return null;
  const { body } = side.note;
  const firstSpan = mergedMatchSpans(body, side.passages)[0];
  if (!firstSpan) return null;
  // Through the end of the passage's first line, so a passage that opens with its own heading counts.
  const lineEnd = body.indexOf('\n', firstSpan[0]);
  const enclosingHeading = noteOutlineHeadings(body.slice(0, lineEnd === -1 ? body.length : lineEnd)).at(-1);
  if (!enclosingHeading) return null;
  const enclosingSlug = headingSlug(enclosingHeading.text);
  return sections.some((section) => section.slug === enclosingSlug) ? enclosingSlug : null;
}
