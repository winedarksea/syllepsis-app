// Which categories a Notebox action may write, and whether a typed name is one core accepts.

import { categoriesForPickers } from '../../lib/categoryVisibility';
import type { CategoryListing } from '../../types';

/** Categories a Notebox action may write (core's `refuse_unaddable_category`). */
export function categoriesNoteboxMayAssign(categories: readonly CategoryListing[]): CategoryListing[] {
  return categoriesForPickers(categories).filter((category) => !category.hide_tagged_notes && !category.exclude_from_search);
}

export function categoryNameProblem(name: string): string | null {
  if (!name) return 'Enter a category name';
  if (/\s/.test(name)) return 'Category names have no spaces';
  return null;
}
