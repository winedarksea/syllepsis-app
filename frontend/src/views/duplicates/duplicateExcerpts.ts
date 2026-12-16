// The compact comparison's excerpts: each matched passage with a little text around it, so both
// sides of a pair fit one phone screen. A side with no resolvable passage (a near-duplicate found
// by similarity alone, or a body edited since the scan) shows its opening instead, labelled so.

import {
  mergedMatchSpans, segmentsWithin, type BodySegment, type HighlightedPassage, type MatchSpan,
} from './passageHighlightSegments';

/** Characters of surrounding text kept on each side of a matched passage. */
export const EXCERPT_CONTEXT_CHARACTERS = 120;
/** Matched passages shown per side; the rest are counted ("2 more matches"). */
export const MAX_EXCERPTS_PER_SIDE = 3;
/** Characters of a side's opening shown when nothing matched. */
export const OPENING_EXCERPT_CHARACTERS = 200;

export interface BodyExcerpt {
  segments: BodySegment[];
  /** Text was cut before / after this excerpt (rendered as an ellipsis). */
  startsMidBody: boolean;
  endsMidBody: boolean;
}

export interface SideExcerpts {
  excerpts: BodyExcerpt[];
  /** False when the excerpt is the note's opening, not a matched passage. */
  showsMatches: boolean;
  /** Matched passages left out by MAX_EXCERPTS_PER_SIDE. */
  omittedMatchCount: number;
}

const WHITESPACE_PATTERN = /\s/;
const HIGH_SURROGATE_PATTERN = /[\uD800-\uDBFF]/;
const LOW_SURROGATE_PATTERN = /[\uDC00-\uDFFF]/;

/** True when a cut at `index` would fall between the two UTF-16 halves of one code point (emoji,
 * CJK extension characters). Such a cut leaves a lone surrogate that renders as a replacement glyph. */
function splitsSurrogatePair(body: string, index: number): boolean {
  if (index <= 0 || index >= body.length) return false;
  return HIGH_SURROGATE_PATTERN.test(body[index - 1]) && LOW_SURROGATE_PATTERN.test(body[index]);
}

/** Moves a cut forward to just after the next whitespace, so it does not split a word, but never
 * past `limit` (the passage itself). With no whitespace, a cut inside a surrogate pair steps
 * forward one code unit: the window drops the whole character rather than keeping half of it. */
function snapStartToWordBoundary(body: string, start: number, limit: number): number {
  if (start === 0) return 0;
  for (let index = start; index < limit; index += 1) {
    if (WHITESPACE_PATTERN.test(body[index])) return index + 1;
  }
  return splitsSurrogatePair(body, start) ? start + 1 : start;
}

/** Moves a cut back to the last whitespace, never before `limit` (the passage's end). With no
 * whitespace, a cut inside a surrogate pair steps back one code unit, so the pair is dropped whole. */
function snapEndToWordBoundary(body: string, end: number, limit: number): number {
  if (end === body.length) return end;
  for (let index = end; index > limit; index -= 1) {
    if (WHITESPACE_PATTERN.test(body[index - 1])) return index - 1;
  }
  return splitsSurrogatePair(body, end) ? end - 1 : end;
}

/** Context windows around each span, merged where they touch. */
function contextWindows(body: string, spans: MatchSpan[], contextCharacters: number): MatchSpan[] {
  const windows: MatchSpan[] = [];
  for (const [spanStart, spanEnd] of spans) {
    const start = snapStartToWordBoundary(body, Math.max(0, spanStart - contextCharacters), spanStart);
    const end = snapEndToWordBoundary(body, Math.min(body.length, spanEnd + contextCharacters), spanEnd);
    const last = windows[windows.length - 1];
    if (last && start <= last[1]) last[1] = Math.max(last[1], end);
    else windows.push([start, end]);
  }
  return windows;
}

function excerptOf(body: string, spans: MatchSpan[], [start, end]: MatchSpan, differenceSpans: MatchSpan[] = []): BodyExcerpt {
  return {
    segments: segmentsWithin(body, spans, start, end, differenceSpans),
    startsMidBody: start > 0,
    endsMidBody: end < body.length,
  };
}

/** One side's excerpts: its matched passages and differing words in context, or its opening when
 * none resolves. */
export function sideExcerpts(
  body: string, passages: HighlightedPassage[], differences: HighlightedPassage[] = [],
): SideExcerpts {
  if (body.trim() === '') return { excerpts: [], showsMatches: false, omittedMatchCount: 0 };
  const spans = mergedMatchSpans(body, passages);
  const differenceSpans = mergedMatchSpans(body, differences);
  const shownSpans = mergedMatchSpans(body, [...passages, ...differences]);
  if (shownSpans.length === 0) {
    const openingEnd = snapEndToWordBoundary(body, Math.min(body.length, OPENING_EXCERPT_CHARACTERS), 0);
    return { excerpts: [excerptOf(body, [], [0, openingEnd])], showsMatches: false, omittedMatchCount: 0 };
  }
  const windows = contextWindows(body, shownSpans, EXCERPT_CONTEXT_CHARACTERS);
  const shownWindows = windows.slice(0, MAX_EXCERPTS_PER_SIDE);
  const lastShownEnd = shownWindows[shownWindows.length - 1][1];
  return {
    excerpts: shownWindows.map((window) => excerptOf(body, spans, window, differenceSpans)),
    showsMatches: true,
    omittedMatchCount: spans.filter(([spanStart]) => spanStart >= lastShownEnd).length,
  };
}
