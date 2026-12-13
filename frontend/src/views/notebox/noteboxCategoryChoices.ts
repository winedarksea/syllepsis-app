// Which categories a Notebox action may write, and whether a typed name is one core accepts.
// Mirrors core's `refuse_unaddable_category`: a category hidden from lists, or one that hides or
// excludes its notes (itself or through an ancestor), would change the notes' privacy as a side
// effect, so core refuses it. Checking here saves the writer a round trip that only fails.

import type { CategoryListing } from '../../types';

/** Why core refuses to add this known category, or null when it may be added. */
function withheldCategoryReason(
  category: CategoryListing,
  categoriesByName: ReadonlyMap<string, CategoryListing>,
): string | null {
  if (category.hidden_in_lists) return `#${category.name} is hidden; add it from the note's categories if you mean to`;
  const visited = new Set<string>();
  for (let current: CategoryListing | undefined = category; current && !visited.has(current.name);
    current = current.parent ? categoriesByName.get(current.parent) : undefined) {
    visited.add(current.name);
    if (current.hide_tagged_notes) return `#${category.name} hides its notes; add it from the note's categories if you mean to`;
    if (current.exclude_from_search) return `#${category.name} is excluded from search; add it from the note's categories if you mean to`;
  }
  return null;
}

function categoriesByNameOf(categories: readonly CategoryListing[]): Map<string, CategoryListing> {
  return new Map(categories.map((category) => [category.name, category]));
}

/** Categories a Notebox action may write. */
export function categoriesNoteboxMayAssign(categories: readonly CategoryListing[]): CategoryListing[] {
  const categoriesByName = categoriesByNameOf(categories);
  return categories.filter((category) => withheldCategoryReason(category, categoriesByName) === null);
}

/** Why a typed category name cannot be added, or null when core will accept it. */
export function categoryNameProblem(name: string, categories: readonly CategoryListing[]): string | null {
  if (!name) return 'Enter a category name';
  if (/\s/.test(name)) return 'Category names have no spaces';
  const categoriesByName = categoriesByNameOf(categories);
  const known = categoriesByName.get(name);
  return known ? withheldCategoryReason(known, categoriesByName) : null;
}
