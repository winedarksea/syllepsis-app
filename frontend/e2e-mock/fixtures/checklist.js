// The mock's one reading of a note's checklist, restating core's markdown/checklist.rs (the
// frontend twin in src/lib imports without file extensions, which the Node-run tests cannot
// resolve). No code masking: the fixture bodies have no checklist examples inside code.

const CHECKLIST_ITEM = /^([\s>]*(?:[-*+]|\d+[.)])\s+\[)(.)\](?:\s|$)/;
const STATUS_BY_MARKER = {
  ' ': 'open', '/': 'active', '?': 'needs_clarification', '>': 'deferred', '-': 'cancelled', x: 'done', X: 'done',
};
const MARKER_OF_CHECKED_STATE = { true: 'x', false: ' ' };
// core NEXT_OPEN_ITEM_MAX_CHARS
const NEXT_OPEN_ITEM_MAX_CHARS = 120;

/** Every item in document order: `{ index, status, text }`. */
export function checklistItems(body) {
  const items = [];
  for (const line of body.split('\n')) {
    const match = CHECKLIST_ITEM.exec(line);
    const status = match && STATUS_BY_MARKER[match[2]];
    if (status) items.push({ index: items.length, status, text: line.slice(match[0].length).trim() });
  }
  return items;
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
  const nextOpenItem = openChecklistItemTexts(body)[0];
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
  let index = -1;
  return body.split('\n').map((line) => {
    const match = CHECKLIST_ITEM.exec(line);
    if (!match || !STATUS_BY_MARKER[match[2]]) return line;
    index += 1;
    const prefix = match[1];
    return index === itemIndex ? `${prefix}${MARKER_OF_CHECKED_STATE[checked]}${line.slice(prefix.length + 1)}` : line;
  }).join('\n');
}
