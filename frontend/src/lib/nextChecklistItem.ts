// "Next · …": the next unchecked item of a checklist, as Notebox rows and task cards show it.

import { withoutHiddenMarkup } from './hiddenMarkup';
import { displayTitle, markdownToPlainPreview } from './utils';

/** Null when nothing is open, or when an untitled note took its title from this very item (saying
 * it twice adds nothing). */
export function nextChecklistItemLine(
  nextOpenItemMarkdown: string | null | undefined,
  shownTitle: string,
): string | null {
  if (!nextOpenItemMarkdown) return null;
  const nextItem = markdownToPlainPreview(withoutHiddenMarkup(nextOpenItemMarkdown));
  const titleNamesNextItem = displayTitle('', '', nextOpenItemMarkdown) === shownTitle || nextItem === shownTitle;
  return nextItem && !titleNamesNextItem ? `Next · ${nextItem}` : null;
}
