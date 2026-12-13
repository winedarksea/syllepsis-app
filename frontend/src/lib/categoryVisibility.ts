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

/** The `names` a list may show: those declared hidden from lists are left out (as on task cards). */
export function categoryNamesVisibleInLists(
  names: readonly string[],
  declaredCategories: readonly CategoryListing[],
): string[] {
  const hiddenNames = new Set(declaredCategories.filter((category) => category.hidden_in_lists).map((category) => category.name));
  return names.filter((name) => !hiddenNames.has(name));
}
