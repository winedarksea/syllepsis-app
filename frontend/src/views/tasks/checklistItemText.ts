// How a checklist item is shown outside the editor: comments dropped and `||cloze||` answers masked,
// as in the rendered note. For display only; whatever is written keeps the item's own text.

import { withoutHiddenMarkup } from '../../lib/hiddenMarkup';

const BLANK_ITEM_TEXT = '(empty item)';

export function shownChecklistItemText(itemText: string): string {
  return withoutHiddenMarkup(itemText).trim() || BLANK_ITEM_TEXT;
}
