// Frontend twin of the core's `markdown::checklist_progress` (crates/syllepsis-core/src/markdown/
// checklist.rs), for the editor's property strip. The core count (TaskEntry.progress) is the one
// the Tasks view shows; the editor counts here instead because it must follow the unsaved body as
// the writer ticks items, and the only core source today is `task_list`, a whole-book read.
// checklistProgress.test.ts runs the core's own test bodies so the two cannot drift apart.
//
// Rules (same as core): `[x]`/`[X]` is done; `[ ]`, `[/]`, `[?]`, `[>]` are open work; `[-]` is
// dropped work and counts toward neither side. Items in fenced code or inline code are examples.
import type { ChecklistProgress } from '../types';

/** A list item opening with a one-character checkbox (core `CHECKLIST_ITEM_RE`). */
const CHECKLIST_ITEM_PATTERN = /^[\s>]*(?:[-*+]|\d+[.)])\s+\[(.)\](?:\s|$)/u;
const DONE_MARKERS = new Set(['x', 'X']);
const OPEN_MARKERS = new Set([' ', '/', '?', '>']);
const CANCELLED_MARKER = '-';
/** Any non-whitespace character; it only has to stop the item pattern matching inside code. */
const CODE_MASK_CHARACTER = '█';
/** A fence opener: up to three spaces of indent (or list/quote markup before it), then a run of
 * three or more backticks or tildes. */
const FENCE_OPENING_PATTERN = /^([\s>]*(?:(?:[-*+]|\d+[.)])\s+)?)(`{3,}|~{3,})/;
const INLINE_CODE_RUN_PATTERN = /`+/g;

function maskText(text: string): string {
  return text.replace(/\S/gu, CODE_MASK_CHARACTER);
}

/** Masks inline code spans on one line: a backtick run closes at the next run of the same length.
 * Unlike CommonMark, a span never crosses a line break; an unclosed run stays literal text. */
function maskInlineCodeOnLine(line: string): string {
  const runs = [...line.matchAll(INLINE_CODE_RUN_PATTERN)];
  let masked = '';
  let copiedUpTo = 0;
  for (let openingIndex = 0; openingIndex < runs.length; openingIndex++) {
    const opening = runs[openingIndex];
    const closingIndex = runs.findIndex(
      (candidate, index) => index > openingIndex && candidate[0].length === opening[0].length,
    );
    if (closingIndex === -1) continue;
    const closing = runs[closingIndex];
    const spanStart = opening.index ?? 0;
    const spanEnd = (closing.index ?? 0) + closing[0].length;
    masked += line.slice(copiedUpTo, spanStart) + maskText(line.slice(spanStart, spanEnd));
    copiedUpTo = spanEnd;
    openingIndex = closingIndex;
  }
  return masked + line.slice(copiedUpTo);
}

/** The body's lines with fenced blocks and inline code masked; line count is unchanged. */
export function maskCodeRegionLines(body: string): string[] {
  const maskedLines: string[] = [];
  let openFence: { character: string; length: number } | null = null;
  for (const line of body.split('\n')) {
    if (openFence) {
      maskedLines.push(maskText(line));
      const closing = line.trim();
      const closesFence = closing.length >= openFence.length
        && [...closing].every((character) => character === openFence?.character);
      if (closesFence) openFence = null;
      continue;
    }
    const fenceOpening = FENCE_OPENING_PATTERN.exec(line);
    if (fenceOpening) {
      openFence = { character: fenceOpening[2][0], length: fenceOpening[2].length };
      maskedLines.push(maskText(line));
      continue;
    }
    maskedLines.push(maskInlineCodeOnLine(line));
  }
  return maskedLines;
}

/** Done / counted checklist items in `body`; `total` excludes cancelled items. */
export function checklistProgress(body: string): ChecklistProgress {
  const progress: ChecklistProgress = { done: 0, total: 0 };
  for (const line of maskCodeRegionLines(body)) {
    const marker = CHECKLIST_ITEM_PATTERN.exec(line)?.[1];
    if (marker === undefined || marker === CANCELLED_MARKER) continue;
    if (DONE_MARKERS.has(marker)) {
      progress.done += 1;
      progress.total += 1;
    } else if (OPEN_MARKERS.has(marker)) {
      progress.total += 1;
    }
  }
  return progress;
}
