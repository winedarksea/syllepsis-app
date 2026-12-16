// The editor's Back button names where it goes: the previous note on the reading trail, or the
// view the trail started from.

import { nextBackEntry, READING_TRAIL_DEFAULT_RETURN_VIEW, type ReadingTrailEntry } from '../lib/readingTrail';
import { useStore } from '../lib/store';
import { truncateWithEllipsis, UNTITLED_DISPLAY_TITLE } from '../lib/utils';
import { viewLabel } from '../lib/viewLabels';
import type { CategoryListing } from '../types';

/** Keeps "Back to “…”" to one line in the editor header. */
export const BACK_LABEL_NOTE_TITLE_MAX_CHARS = 32;

/** The note's title for a trail note, "Notebox", "Book View", or a category's long name. */
export function backDestinationName(
  entry: ReadingTrailEntry | null,
  activeCategory: string | null,
  categories: readonly CategoryListing[],
): string {
  if (entry?.kind === 'note') {
    return truncateWithEllipsis(entry.title || UNTITLED_DISPLAY_TITLE, BACK_LABEL_NOTE_TITLE_MAX_CHARS);
  }
  const returnView = entry?.view ?? READING_TRAIL_DEFAULT_RETURN_VIEW;
  if (returnView === 'category' && activeCategory) {
    const listing = categories.find((category) => category.name === activeCategory);
    return listing?.long_name || activeCategory;
  }
  return viewLabel(returnView);
}

/** "Back to Notebox", "Back to “Title”". Pure, for tests. */
export function backDestinationLabel(...destination: Parameters<typeof backDestinationName>): string {
  const name = backDestinationName(...destination);
  return destination[0]?.kind === 'note' ? `Back to “${name}”` : `Back to ${name}`;
}

/** `name` alone for the phone header, where the arrow already says "back". */
export function useBackDestinationLabel(): { label: string; name: string } {
  const entry = useStore((state) => nextBackEntry(state.readingTrail, state.editingNoteId));
  const activeCategory = useStore((state) => state.activeCategory);
  const categories = useStore((state) => state.categories);
  return {
    label: backDestinationLabel(entry, activeCategory, categories),
    name: backDestinationName(entry, activeCategory, categories),
  };
}
