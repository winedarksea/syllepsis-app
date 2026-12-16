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
  /** Words the other note does not have here; set only where true. */
  isDifference?: true;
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

/** `body[windowStart, windowEnd)` cut into plain and marked runs by `spans`, and those again where
 * `differenceSpans` begin and end (all clipped to the window). */
export function segmentsWithin(
  body: string, spans: MatchSpan[], windowStart: number, windowEnd: number, differenceSpans: MatchSpan[] = [],
): BodySegment[] {
  const cuts = new Set([windowStart, windowEnd]);
  for (const cut of [...spans, ...differenceSpans].flat()) if (cut > windowStart && cut < windowEnd) cuts.add(cut);
  const orderedCuts = [...cuts].sort((left, right) => left - right);
  const covers = (candidates: MatchSpan[], start: number) => candidates.some(([from, to]) => from <= start && start < to);
  return orderedCuts.slice(0, -1).map((start, index) => ({
    text: body.slice(start, orderedCuts[index + 1]),
    isMatch: covers(spans, start),
    ...(covers(differenceSpans, start) && { isDifference: true as const }),
  }));
}

/** The body cut into plain and marked runs; overlapping and touching passages merge into one. */
export function highlightSegments(
  body: string, passages: HighlightedPassage[], differences: HighlightedPassage[] = [],
): BodySegment[] {
  return segmentsWithin(body, mergedMatchSpans(body, passages), 0, body.length, mergedMatchSpans(body, differences));
}
