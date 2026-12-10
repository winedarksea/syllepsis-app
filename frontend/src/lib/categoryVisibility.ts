// Which categories a picker or suggestion list offers. A category hidden from lists (self-hidden,
// under a hidden ancestor, or unreadable; resolved in core) is left out, except names the caller
// must keep, such as categories already assigned to the note, so the current value still shows.
import type { CategoryListing } from '../types';

export function categoriesForPickers<T extends CategoryListing>(
  categories: readonly T[],
  namesToKeep: readonly string[] = [],
): T[] {
  return categories.filter((category) => !category.hidden_in_lists || namesToKeep.includes(category.name));
}
