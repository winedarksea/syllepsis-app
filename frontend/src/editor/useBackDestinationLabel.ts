// The editor's Back button names where it goes: the previous note on the reading trail, or the
// view the trail started from.

import { nextBackEntry, READING_TRAIL_DEFAULT_RETURN_VIEW, type ReadingTrailEntry } from '../lib/readingTrail';
import { useStore } from '../lib/store';
import { truncateWithEllipsis, UNTITLED_DISPLAY_TITLE } from '../lib/utils';
import { viewLabel } from '../lib/viewLabels';
import type { CategoryListing } from '../types';

/** Keeps "Back to “…”" to one line in the editor header. */
export const BACK_LABEL_NOTE_TITLE_MAX_CHARS = 32;

/** "Back to “Title”" for a trail note, "Back to Notebox", "Back to Book View", or "Back to
 * <category long name>" for a category view. Pure, for tests. */
export function backDestinationLabel(
  entry: ReadingTrailEntry | null,
  activeCategory: string | null,
  categories: readonly CategoryListing[],
): string {
  if (entry?.kind === 'note') {
    const title = truncateWithEllipsis(entry.title || UNTITLED_DISPLAY_TITLE, BACK_LABEL_NOTE_TITLE_MAX_CHARS);
    return `Back to “${title}”`;
  }
  const returnView = entry?.view ?? READING_TRAIL_DEFAULT_RETURN_VIEW;
  if (returnView === 'category' && activeCategory) {
    const listing = categories.find((category) => category.name === activeCategory);
    return `Back to ${listing?.long_name || activeCategory}`;
  }
  return `Back to ${viewLabel(returnView)}`;
}

export function useBackDestinationLabel(): string {
  const entry = useStore((state) => nextBackEntry(state.readingTrail, state.editingNoteId));
  const activeCategory = useStore((state) => state.activeCategory);
  const categories = useStore((state) => state.categories);
  return backDestinationLabel(entry, activeCategory, categories);
}
