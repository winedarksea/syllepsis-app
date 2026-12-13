// Search "Open here": where in a note a search passage lands. Search knows the passage (heading,
// verbatim quote) and the query; the editor knows the body. Read-mode Find searches the raw body
// case-insensitively, so every position here is a Find match position, never a rendered offset.

import { findLiteralMatches, normalizeFindPattern, type EditorFindMatch } from '../editor/find';
import type { SearchHitPassage } from '../types';

/** What Search hands the editor for one passage. */
export interface SearchPassageLanding {
  /** Verbatim text of the passage (`SearchHitPassage.quote`), used to find where it is. */
  quote: string;
  /** Nearest heading above the passage; tells repeated quotes apart. */
  heading: string | null;
  /** What Find is prefilled with: the query words found in the quote, else the quote. */
  findPattern: string;
}

/** Where Find opens: the pattern and the index of the match inside the passage. */
export interface PassageFindTarget {
  pattern: string;
  matchIndex: number;
}

/** Query words for the Find pattern: letters and digits, longest first (most specific). */
function queryWordsLongestFirst(query: string): string[] {
  return query.split(/[^\p{L}\p{N}]+/u).filter(Boolean).sort((left, right) => right.length - left.length);
}

/** Find shows "n of m" for what the reader searched, so the whole query or one of its words wins
 * over the quote; a meaning passage has no query word in it, so Find shows the quote itself. */
export function findPatternForPassage(query: string, passage: SearchHitPassage): string {
  if (passage.match_kind === 'meaning') return passage.quote;
  const lowerQuote = passage.quote.toLowerCase();
  const candidates = [query.trim(), ...queryWordsLongestFirst(query)];
  return candidates.find((candidate) => candidate && lowerQuote.includes(candidate.toLowerCase())) ?? passage.quote;
}

export function searchPassageLanding(query: string, passage: SearchHitPassage): SearchPassageLanding {
  return { quote: passage.quote, heading: passage.heading, findPattern: findPatternForPassage(query, passage) };
}

interface HeadingLine {
  start: number;
  plainText: string;
}

const ATX_HEADING_LINE = /^ {0,3}#{1,6}[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$/;
const FENCE_LINE = /^ {0,3}(```|~~~)/;
const MARKDOWN_LINK = /\[([^\]]*)\]\([^)]*\)/g;
const INLINE_EMPHASIS_MARKS = /[*_`~]/g;

/** Heading text as the reader sees it, close enough to compare with a passage's rendered heading. */
function plainHeadingText(markdownHeading: string): string {
  return markdownHeading.replace(MARKDOWN_LINK, '$1').replace(INLINE_EMPHASIS_MARKS, '').replace(/\s+/g, ' ').trim();
}

/** ATX headings outside code fences, with their start in `text`. */
function headingLines(text: string): HeadingLine[] {
  const headings: HeadingLine[] = [];
  let lineStart = 0;
  let insideFence = false;
  for (const line of text.split('\n')) {
    if (FENCE_LINE.test(line)) insideFence = !insideFence;
    else if (!insideFence) {
      const heading = ATX_HEADING_LINE.exec(line);
      if (heading) headings.push({ start: lineStart, plainText: plainHeadingText(heading[1]) });
    }
    lineStart += line.length + 1;
  }
  return headings;
}

function sectionHeadingAt(headings: HeadingLine[], position: number): string | null {
  let current: string | null = null;
  for (const heading of headings) {
    if (heading.start > position) break;
    current = heading.plainText;
  }
  return current;
}

/** A quote can recur (a repeated sentence, a one-word quote): the occurrence under the passage's
 * heading is the passage; without a match there, the first occurrence. */
function occurrenceUnderHeading(
  lowerBody: string, occurrences: EditorFindMatch[], heading: string | null,
): EditorFindMatch {
  if (occurrences.length === 1) return occurrences[0];
  const headings = headingLines(lowerBody);
  const wantedHeading = heading === null ? null : plainHeadingText(heading.toLowerCase());
  return occurrences.find((occurrence) => sectionHeadingAt(headings, occurrence.start) === wantedHeading)
    ?? occurrences[0];
}

/** `null` when the quote is no longer in the body (the note changed since the search). */
export function locatePassageFindTarget(body: string, landing: SearchPassageLanding): PassageFindTarget | null {
  const quote = normalizeFindPattern(landing.quote);
  const quoteOccurrences = findLiteralMatches(body, quote);
  if (quoteOccurrences.length === 0) return null;
  // findLiteralMatches positions index the lowercased body, so headings are read from it too.
  const lowerBody = body.toLowerCase();
  const passageQuote = occurrenceUnderHeading(lowerBody, quoteOccurrences, landing.heading);
  const preferredPattern = normalizeFindPattern(landing.findPattern);
  const offsetInQuote = preferredPattern ? quote.toLowerCase().indexOf(preferredPattern.toLowerCase()) : -1;
  const pattern = offsetInQuote >= 0 ? preferredPattern : quote;
  const targetStart = passageQuote.start + Math.max(offsetInQuote, 0);
  // Find's matches never overlap, so the target may sit inside a match rather than start one.
  const matchIndex = findLiteralMatches(body, pattern).findIndex((match) => match.end > targetStart);
  return matchIndex >= 0 ? { pattern, matchIndex } : null;
}
