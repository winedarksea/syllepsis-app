// Categories pinned to the top of the sidebar, per book and per device (localStorage keyed by book
// path), in the order they were pinned. Pins name categories; one renamed or deleted since simply
// stops showing (the sidebar only lists pins that match a declared category).

import { useMemo } from 'react';
import { create } from 'zustand';
import type { CategoryListing } from '../types';
import { browserStorage } from './browserStorage';

const PINNED_CATEGORIES_KEY_PREFIX = 'syllepsis.pinnedCategories';
const NO_PINNED_CATEGORIES: readonly string[] = [];

function pinnedCategoriesKey(bookPath: string): string {
  return `${PINNED_CATEGORIES_KEY_PREFIX}.${bookPath}`;
}

/** The stored pins for `bookPath`; anything unreadable counts as no pins. */
export function readPinnedCategoryNames(bookPath: string): readonly string[] {
  try {
    const parsed: unknown = JSON.parse(browserStorage()?.getItem(pinnedCategoriesKey(bookPath)) ?? 'null');
    if (!Array.isArray(parsed)) return NO_PINNED_CATEGORIES;
    const names = parsed.filter((name): name is string => typeof name === 'string' && name !== '');
    return [...new Set(names)];
  } catch {
    return NO_PINNED_CATEGORIES;
  }
}

function writePinnedCategoryNames(bookPath: string, names: readonly string[]): void {
  try {
    browserStorage()?.setItem(pinnedCategoriesKey(bookPath), JSON.stringify(names));
  } catch {
    // Quota or privacy-mode refusal: the pin still holds for this session.
  }
}

interface PinnedCategoriesState {
  /** Pins changed this session, by book path; a book missing here reads from storage. */
  pinnedNamesByBookPath: Readonly<Record<string, readonly string[]>>;
  setCategoryPinned: (bookPath: string, categoryName: string, pinned: boolean) => void;
}

export const usePinnedCategoriesStore = create<PinnedCategoriesState>((set, get) => ({
  pinnedNamesByBookPath: {},
  setCategoryPinned: (bookPath, categoryName, pinned) => {
    const current = get().pinnedNamesByBookPath[bookPath] ?? readPinnedCategoryNames(bookPath);
    const alreadyPinned = current.includes(categoryName);
    if (alreadyPinned === pinned) return;
    const next = pinned ? [...current, categoryName] : current.filter((name) => name !== categoryName);
    writePinnedCategoryNames(bookPath, next);
    set((state) => ({ pinnedNamesByBookPath: { ...state.pinnedNamesByBookPath, [bookPath]: next } }));
  },
}));

/** Pinned category names for the book at `bookPath` (none when no book is open), oldest pin first. */
export function usePinnedCategoryNames(bookPath: string | null): readonly string[] {
  const changedThisSession = usePinnedCategoriesStore((state) =>
    bookPath === null ? undefined : state.pinnedNamesByBookPath[bookPath]);
  const stored = useMemo(
    () => (bookPath === null ? NO_PINNED_CATEGORIES : readPinnedCategoryNames(bookPath)),
    [bookPath],
  );
  return changedThisSession ?? stored;
}

/** Pins in pin order, matched to declared categories. A pin whose category was renamed or deleted
 * is skipped, and so is one now hidden in lists: pinning must not undo hiding. */
export function pinnedCategoryListings(
  pinnedNames: readonly string[],
  categories: readonly CategoryListing[],
): CategoryListing[] {
  const categoriesByName = new Map(categories.map((category) => [category.name, category]));
  return pinnedNames
    .map((name) => categoriesByName.get(name))
    .filter((category): category is CategoryListing => category !== undefined && !category.hidden_in_lists);
}
