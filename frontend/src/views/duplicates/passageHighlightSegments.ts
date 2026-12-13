// Cutting a note body into plain and marked runs for PassageHighlight. Backend ranges are UTF-8
// byte offsets; they are resolved to string indices with the overlap banner's helper, and a range
// that no longer fits the body (it changed since the scan) is skipped rather than marking wrong text.

import { resolvePassageRange } from '../../editor/overlapBannerText';
import type { PassageRange } from '../../types';

/** A range to mark, with the text the backend saw there when it sent it (only the queried note's
 * side carries text; the other side is checked for fit alone). */
export interface HighlightedPassage {
  range: PassageRange;
  expectedText?: string;
}

export interface BodySegment {
  text: string;
  isMatch: boolean;
}

/** A marked run as string indices into the body: `[start, end)`. */
export type MatchSpan = [start: number, end: number];

/** The passages resolved against `body`, sorted, with overlapping and touching ones merged. */
export function mergedMatchSpans(body: string, passages: HighlightedPassage[]): MatchSpan[] {
  const spans = passages
    .map((passage) => resolvePassageRange(body, passage.range, passage.expectedText))
    .filter((span) => span !== null)
    .map((span) => [span.start, span.end] as MatchSpan)
    .sort((left, right) => left[0] - right[0]);
  const merged: MatchSpan[] = [];
  for (const [start, end] of spans) {
    const last = merged[merged.length - 1];
    if (last && start <= last[1]) last[1] = Math.max(last[1], end);
    else merged.push([start, end]);
  }
  return merged;
}

/** `body[windowStart, windowEnd)` cut into plain and marked runs by `spans` (clipped to the window). */
export function segmentsWithin(body: string, spans: MatchSpan[], windowStart: number, windowEnd: number): BodySegment[] {
  const segments: BodySegment[] = [];
  let cursor = windowStart;
  for (const [spanStart, spanEnd] of spans) {
    const start = Math.max(spanStart, windowStart);
    const end = Math.min(spanEnd, windowEnd);
    if (start >= end) continue;
    if (start > cursor) segments.push({ text: body.slice(cursor, start), isMatch: false });
    segments.push({ text: body.slice(start, end), isMatch: true });
    cursor = end;
  }
  if (cursor < windowEnd) segments.push({ text: body.slice(cursor, windowEnd), isMatch: false });
  return segments;
}

/** The body cut into plain and marked runs; overlapping and touching passages merge into one. */
export function highlightSegments(body: string, passages: HighlightedPassage[]): BodySegment[] {
  return segmentsWithin(body, mergedMatchSpans(body, passages), 0, body.length);
}
