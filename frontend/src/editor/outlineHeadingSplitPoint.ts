// Which of core's split points is the heading clicked in the outline. Headings repeat ("Setup" in
// every trial), so the match is by position, never by text, and it is checked: when the outline and
// the text about to be cut disagree, the writer is told to choose rather than shown a guess.

import type { HeadingSplitPoint } from '../types';
import { lexNoteMarkdown } from './rail/railMarkdownTokens';
import { noteOutlineHeadings } from './rail/noteOutline';
import { utf8ByteOffsetToUtf16Index } from './splitOffset';

/** A heading picked in the outline, as it stood in the text that outline was read from. */
export interface OutlineHeadingRequest {
  headingIndex: number;
  outlinedBody: string;
}

export type OutlineHeadingSplitMatch =
  | { kind: 'split-point'; splitPoint: HeadingSplitPoint }
  /** The heading is the note's first text, so a split there would leave the first note empty. */
  | { kind: 'starts-the-note'; headingText: string }
  | { kind: 'not-found' };

const NOT_FOUND: OutlineHeadingSplitMatch = { kind: 'not-found' };

/** Finds the requested heading among `splitPoints`, core's list for `body` (which may be newer
 *  than the text the outline showed). */
export function matchOutlineHeadingToSplitPoint(
  { headingIndex, outlinedBody }: OutlineHeadingRequest,
  body: string,
  splitPoints: readonly HeadingSplitPoint[],
): OutlineHeadingSplitMatch {
  const headings = noteOutlineHeadings(body);
  const heading = headings[headingIndex];
  if (!heading) return NOT_FOUND;
  if (outlinedBody !== body) {
    const outlinedHeadings = noteOutlineHeadings(outlinedBody);
    const sameHeadings = outlinedHeadings.length === headings.length
      && outlinedHeadings.every((outlined, index) => outlined.slug === headings[index].slug);
    if (!sameHeadings) return NOT_FOUND;
  }
  // Core leaves out only a heading that starts the note, so the two lists line up from the end.
  const headingsLeftOut = headings.length - splitPoints.length;
  if (headingIndex === 0 && headingsLeftOut === 1) {
    const firstBlock = lexNoteMarkdown(body).find((token) => token.type !== 'space');
    return firstBlock?.type === 'heading' ? { kind: 'starts-the-note', headingText: heading.text } : NOT_FOUND;
  }
  const splitPoint = splitPoints[headingIndex - headingsLeftOut];
  if (!splitPoint || splitPoint.level !== heading.level) return NOT_FOUND;
  // The outline has its own markdown parser; should it ever disagree with core's about what is a
  // heading, counting the headings before the cut catches it.
  const textBeforeSplit = body.slice(0, utf8ByteOffsetToUtf16Index(body, splitPoint.byte_start));
  return noteOutlineHeadings(textBeforeSplit).length === headingIndex ? { kind: 'split-point', splitPoint } : NOT_FOUND;
}
