// The mock's one reading of a note's checklist, restating core's markdown/checklist.rs (the
// frontend twin in src/lib imports without file extensions, which the Node-run tests cannot
// resolve). No code masking: the fixture bodies have no checklist examples inside code.
import { maskClozes } from '../../src/lib/hiddenMarkup.ts';

const CHECKLIST_ITEM = /^([\s>]*(?:[-*+]|\d+[.)])\s+\[)(.)\](?:\s|$)/;
const STATUS_BY_MARKER = {
  ' ': 'open', '/': 'active', '?': 'needs_clarification', '>': 'deferred', '-': 'cancelled', x: 'done', X: 'done',
};
/** core COMMENT_RE: items inside a comment are not part of the visible note. */
const COMMENT_SPAN = /%%[\s\S]*?%%/g;
const blankComments = (body) => body.replace(COMMENT_SPAN, (comment) => comment.replace(/[^\r\n]/g, ' '));
const MARKER_OF_CHECKED_STATE = { true: 'x', false: ' ' };
// core NEXT_OPEN_ITEM_MAX_CHARS
const NEXT_OPEN_ITEM_MAX_CHARS = 120;

/** Every item outside comments: its line, its text as written and as a row may show it. */
function locatedChecklistItems(body) {
  const originalLines = body.split('\n');
  return blankComments(body).split('\n').flatMap((visibleLine, lineIndex) => {
    const match = CHECKLIST_ITEM.exec(visibleLine);
    const status = match && STATUS_BY_MARKER[match[2]];
    if (!status) return [];
    const textStart = match[0].length;
    return [{
      lineIndex, status, markerColumn: match[1].length, text: originalLines[lineIndex].slice(textStart).trim(),
      visibleText: maskClozes(visibleLine.slice(textStart).split(/\s+/).filter(Boolean).join(' ')),
    }];
  });
}

/** Every item in document order: `{ index, status, text }`. */
export function checklistItems(body) {
  return locatedChecklistItems(body).map(({ status, text }, index) => ({ index, status, text }));
}

const isOpenItem = (item) => item.status !== 'done' && item.status !== 'cancelled';

export function openChecklistItemTexts(body) {
  return checklistItems(body).filter((item) => isOpenItem(item) && item.text).map((item) => item.text);
}

/** Cancelled items count toward neither side. */
export function checklistProgress(body) {
  const items = checklistItems(body);
  const done = items.filter((item) => item.status === 'done').length;
  return { done, total: done + items.filter(isOpenItem).length };
}

/** core checklist_summary: what a list row shows; null without a counted item. */
export function checklistSummary(body) {
  const progress = checklistProgress(body);
  if (progress.total === 0) return null;
  const nextOpenItem = locatedChecklistItems(body).find((item) => isOpenItem(item) && item.visibleText)?.visibleText;
  return { ...progress, next_open_item: nextOpenItem ? Array.from(nextOpenItem).slice(0, NEXT_OPEN_ITEM_MAX_CHARS).join('') : null };
}

/** core NoteChecklist; like core's, the revision covers the items only, not the text around them. */
export function noteChecklist(note) {
  const items = checklistItems(note.body);
  return {
    note_id: note.id,
    revision: JSON.stringify(items.map((item) => [item.status, item.text])),
    items,
    progress: checklistProgress(note.body),
  };
}

/** `body` with only the marker of item `itemIndex` changed. */
export function bodyWithItemChecked(body, itemIndex, checked) {
  const { lineIndex, markerColumn } = locatedChecklistItems(body)[itemIndex];
  const lines = body.split('\n');
  const line = lines[lineIndex];
  lines[lineIndex] = `${line.slice(0, markerColumn)}${MARKER_OF_CHECKED_STATE[checked]}${line.slice(markerColumn + 1)}`;
  return lines.join('\n');
}
