// Frontend twin of the core's `markdown::checklist_progress` (crates/syllepsis-core/src/markdown/
// checklist.rs), for the editor's property strip. The core count (TaskEntry.progress) is the one
// the Tasks view shows; the editor counts here instead because it must follow the unsaved body as
// the writer ticks items, and the only core source today is `task_list`, a whole-book read.
// checklistProgress.test.ts runs the core's own test bodies so the two cannot drift apart.
//
// Rules (same as core): `[x]`/`[X]` is done; `[ ]`, `[/]`, `[?]`, `[>]` are open work; `[-]` is
// dropped work and counts toward neither side. Items in code (fenced, indented or inline) are
// examples, and items in a `%%comment%%` are not part of the visible note.
import type { ChecklistProgress } from '../types';
import { maskCodeRegionLines } from './checklistCodeMask';

/** A list item opening with a one-character checkbox (core `CHECKLIST_ITEM_RE`). */
const CHECKLIST_ITEM_PATTERN = /^[\s>]*(?:[-*+]|\d+[.)])\s+\[(.)\](?:\s|$)/u;
/** Core `COMMENT_RE`; an unclosed `%%` is text. */
const COMMENT_SPAN_PATTERN = /%%[\s\S]*?%%/g;
const DONE_MARKERS = new Set(['x', 'X']);
const OPEN_MARKERS = new Set([' ', '/', '?', '>']);
const CANCELLED_MARKER = '-';

/** The body's lines with comments blanked and code masked; what is left keeps its position.
 * Comments go first, as in core, so a fence inside one opens no code block. */
function visibleLinesWithCodeMasked(body: string): string[] {
  return maskCodeRegionLines(body.replace(COMMENT_SPAN_PATTERN, (comment) => comment.replace(/[^\r\n]/g, ' ')));
}

/** Done / counted checklist items in `body`; `total` excludes cancelled items. */
export function checklistProgress(body: string): ChecklistProgress {
  const progress: ChecklistProgress = { done: 0, total: 0 };
  for (const line of visibleLinesWithCodeMasked(body)) {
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

/**
 * Texts of the open (unfinished, not cancelled) checklist items in `body`, in document order: what
 * "Finish and create follow-up" offers to carry over. Each is the line after its checkbox, trimmed,
 * exactly as core `checklist_items` reads it, so the backend can confirm every carried item is
 * still open; a `%%comment%%` on its line is kept, so carrying an item loses nothing. Items with no
 * text are left out (there is nothing to carry).
 */
export function openChecklistItemTexts(body: string): string[] {
  const originalLines = body.split('\n');
  const openItemTexts: string[] = [];
  visibleLinesWithCodeMasked(body).forEach((maskedLine, lineIndex) => {
    const match = CHECKLIST_ITEM_PATTERN.exec(maskedLine);
    if (!match || !OPEN_MARKERS.has(match[1])) return;
    // Masking never touches the item prefix (it holds no code), so its length is the same in
    // the original line. Core reads lines without their `\r`, so trimming matches it.
    const itemText = originalLines[lineIndex].slice(match[0].length).trim();
    if (itemText) openItemTexts.push(itemText);
  });
  return openItemTexts;
}
