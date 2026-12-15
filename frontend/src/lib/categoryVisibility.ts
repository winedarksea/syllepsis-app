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

/** Whether `holds` for the category or one above it: core's category flags reach subcategories. */
function holdsForCategoryOrAncestor(
  categoryName: string, declaredCategories: readonly CategoryListing[], holds: (category: CategoryListing) => boolean,
): boolean {
  const visitedNames = new Set<string>();
  for (let name: string | null | undefined = categoryName; name && !visitedNames.has(name);) {
    visitedNames.add(name);
    const category = declaredCategories.find((declared) => declared.name === name);
    if (category && holds(category)) return true;
    name = category?.parent;
  }
  return false;
}

/** Whether notes tagged `categoryName` are left out of lists, by the category or one above it. A
 * guess for a hint before a note exists; a note's own `hidden_by_categories` is core's answer. */
export function categoryHidesItsNotes(categoryName: string, declaredCategories: readonly CategoryListing[]): boolean {
  return holdsForCategoryOrAncestor(categoryName, declaredCategories, (category) => category.hide_tagged_notes === true);
}

/** Whether notes tagged `categoryName` are kept out of search, by the category or one above it. A
 * note does not say so itself: only its own exclusion is in its metadata. */
export function categoryKeepsItsNotesOutOfSearch(
  categoryName: string, declaredCategories: readonly CategoryListing[],
): boolean {
  return holdsForCategoryOrAncestor(categoryName, declaredCategories, (category) => category.exclude_from_search === true);
}

/** The `names` a list may show: those declared hidden from lists are left out (as on task cards). */
export function categoryNamesVisibleInLists(
  names: readonly string[],
  declaredCategories: readonly CategoryListing[],
): string[] {
  const hiddenNames = new Set(declaredCategories.filter((category) => category.hidden_in_lists).map((category) => category.name));
  return names.filter((name) => !hiddenNames.has(name));
}
