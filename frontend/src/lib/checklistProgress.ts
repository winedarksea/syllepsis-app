// Frontend twin of the core's `markdown::checklist_progress` (crates/syllepsis-core/src/markdown/
// checklist.rs), for the editor's property strip. The core count (TaskEntry.progress) is the one
// the Tasks view shows; the editor counts here instead because it must follow the unsaved body as
// the writer ticks items, and the only core source today is `task_list`, a whole-book read.
// checklistProgress.test.ts runs the core's own test bodies so the two cannot drift apart.
//
// Rules (same as core): `[x]`/`[X]` is done; `[ ]`, `[/]`, `[?]`, `[>]` are open work; `[-]` is
// dropped work and counts toward neither side. Items in fenced code or inline code are examples.
import type { ChecklistProgress } from '../types';
import { maskCodeRegionLines } from './checklistCodeMask';

/** A list item opening with a one-character checkbox (core `CHECKLIST_ITEM_RE`). */
const CHECKLIST_ITEM_PATTERN = /^[\s>]*(?:[-*+]|\d+[.)])\s+\[(.)\](?:\s|$)/u;
const DONE_MARKERS = new Set(['x', 'X']);
const OPEN_MARKERS = new Set([' ', '/', '?', '>']);
const CANCELLED_MARKER = '-';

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
