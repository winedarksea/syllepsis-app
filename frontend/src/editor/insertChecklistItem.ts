// Insert ▸ Checklist: a bullet that starts with `[ ] `, which is how Edit mode already shows and
// stores a checklist item (`- [ ] …`).

import { $insertList, $isListItemNode } from '@lexical/list';
import { $findMatchingParent, $getSelection, $isRangeSelection } from 'lexical';

const UNCHECKED_ITEM_PREFIX = '[ ] ';

/** Turns the line the caret is on into an unchecked item; its text is kept. */
export function $insertChecklistItem(): void {
  const selection = $getSelection();
  if (!$isRangeSelection(selection)) return;
  if (!selection.isCollapsed()) selection.focus.set(selection.anchor.key, selection.anchor.offset, selection.anchor.type);
  $insertList('bullet');
  const itemSelection = $getSelection();
  if (!$isRangeSelection(itemSelection)) return;
  const item = $findMatchingParent(itemSelection.anchor.getNode(), $isListItemNode);
  if (!item || item.getTextContent().startsWith(UNCHECKED_ITEM_PREFIX)) return;
  item.selectStart().insertText(UNCHECKED_ITEM_PREFIX);
  item.selectEnd();
}
