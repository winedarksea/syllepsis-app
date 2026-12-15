// Frontend twin of the core's `markdown::checklist_progress` (crates/syllepsis-core/src/markdown/
// checklist.rs), for the editor's property strip. The core count (TaskEntry.progress) is the one
// the Tasks view shows; the editor counts here instead because it must follow the unsaved body as
// the writer ticks items, and the only core source today is `task_list`, a whole-book read.
// checklistProgress.test.ts runs the core's own test bodies so the two cannot drift apart.
//
// Rules (same as core): `[x]`/`[X]` is done; `[ ]`, `[/]`, `[?]`, `[>]` are open work; `[-]` is
// dropped work and counts toward neither side. Items in code (fenced, indented or inline) are
// examples, and items in a `%%comment%%` are not part of the visible note.
import type { ChecklistProgress, ChecklistSummary, NoteDto } from '../types';
import { maskCodeRegionLines } from './checklistCodeMask';
import { maskClozes, withoutComments } from './hiddenMarkup';

/** A list item opening with a one-character checkbox (core `CHECKLIST_ITEM_RE`). */
const CHECKLIST_ITEM_PATTERN = /^[\s>]*(?:[-*+]|\d+[.)])\s+\[(.)\](?:\s|$)/u;
/** Core `COMMENT_RE`; an unclosed `%%` is text. */
const COMMENT_SPAN_PATTERN = /%%[\s\S]*?%%/g;
const DONE_MARKERS = new Set(['x', 'X']);
const OPEN_MARKERS = new Set([' ', '/', '?', '>']);
const CANCELLED_MARKER = '-';
/** Core `NEXT_OPEN_ITEM_MAX_CHARS`. */
const NEXT_OPEN_ITEM_MAX_CHARS = 120;
/** A list item cut off inside its checkbox: what a body preview can end on. */
const CUT_CHECKLIST_ITEM_PATTERN = /^[\s>]*(?:[-*+]|\d+[.)])(?:\s+(?:\[.?\]?)?)?$/u;
const INDENTED_TEXT_PATTERN = /^\s+\S/;

/** `body` with comments turned into spaces, so what is left keeps its position. */
function withCommentsBlanked(body: string): string {
  return body.replace(COMMENT_SPAN_PATTERN, (comment) => comment.replace(/[^\r\n]/g, ' '));
}

/** The body's lines with comments blanked and code masked. Comments go first, as in core, so a
 * fence inside one opens no code block. */
function visibleLinesWithCodeMasked(body: string): string[] {
  return maskCodeRegionLines(withCommentsBlanked(body));
}

/** Core `checklist_summary`'s `next_open_item`: the first open item with text, for showing in a row.
 * Comments are left out and cloze answers masked before the cut, which could otherwise lose the
 * closing `||` and show the answer. `body` must be whole. */
function nextOpenItemText(body: string): string | null {
  const visibleLines = withCommentsBlanked(body).split('\n');
  for (const [lineIndex, maskedLine] of visibleLinesWithCodeMasked(body).entries()) {
    const match = CHECKLIST_ITEM_PATTERN.exec(maskedLine);
    if (!match || !OPEN_MARKERS.has(match[1])) continue;
    const visibleText = maskClozes(visibleLines[lineIndex].slice(match[0].length).split(/\s+/).filter(Boolean).join(' '));
    if (visibleText) return Array.from(visibleText).slice(0, NEXT_OPEN_ITEM_MAX_CHARS).join('');
  }
  return null;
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

/** `body`'s checklist as core's `checklist_summary` sends it with a list preview, or null when it
 * has no counted item. `body` must be whole: a cut one cannot establish progress. */
export function checklistSummary(body: string): ChecklistSummary | null {
  // Masking reads the whole body as markdown and rows ask this on render, so most notes stop here.
  if (!withCommentsBlanked(body).split('\n').some((line) => CHECKLIST_ITEM_PATTERN.test(line))) return null;
  const progress = checklistProgress(body);
  if (progress.total === 0) return null;
  return { ...progress, next_open_item: nextOpenItemText(body) };
}

/** The checklist of a note in any list. Only list previews carry `checklist`; a note a row wrote
 * itself comes back whole, with `checklist` null whatever its body holds, so it is counted here.
 * Null for a PIN-locked note, unlocked or not, as in core. */
export function noteChecklistSummary(
  note: Pick<NoteDto, 'body' | 'body_is_preview' | 'checklist' | 'pin_locked'>,
): ChecklistSummary | null {
  if (note.pin_locked) return null;
  return note.body_is_preview ? note.checklist ?? null : checklistSummary(note.body);
}

/** `body` (whole or cut to a preview) without its checklist items and their indented continuation
 * lines, for a preview beside a row that already names the next item. Comments go first: dropping
 * a line that opens or closes one would leave the rest of the comment as visible prose. */
export function bodyWithoutChecklistItems(body: string): string {
  const visibleBody = withoutComments(body);
  const originalLines = visibleBody.split('\n');
  const keptLines: string[] = [];
  let insideItem = false;
  maskCodeRegionLines(visibleBody).forEach((maskedLine, lineIndex) => {
    if (CHECKLIST_ITEM_PATTERN.test(maskedLine)) {
      insideItem = true;
      return;
    }
    insideItem = insideItem && INDENTED_TEXT_PATTERN.test(maskedLine);
    const isCutItem = lineIndex === originalLines.length - 1 && CUT_CHECKLIST_ITEM_PATTERN.test(maskedLine);
    if (!insideItem && !isCutItem) keptLines.push(originalLines[lineIndex]);
  });
  return keptLines.join('\n');
}
