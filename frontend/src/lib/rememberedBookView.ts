// The view a book reopens on: each book remembers the last list or tool view shown in it, per
// device (localStorage, keyed by book path). No presets: a book never opened here starts on the
// Notebox. Pure storage; useRememberLastBookView records changes while a book is open.

import type { BookInfo, CategoryListing } from '../types';
import { browserStorage } from './browserStorage';
import type { View } from './store';
import { VIEW_LABELS } from './viewLabels';

const REMEMBERED_BOOK_VIEW_KEY_PREFIX = 'syllepsis.lastBookView';

/** Where a book never opened on this device (or with nothing usable remembered) starts. */
export const NEW_BOOK_STARTING_VIEW: View = 'unsorted';

/** Views a book never reopens on. The editor needs a note (the list it was opened from is what
 * gets remembered); Settings is app-wide, not part of the book; Privacy lists hidden notes, which
 * must not be the first thing shown when a book opens (they are what a PIN lock is guarding). */
const VIEWS_NEVER_REOPENED_ON: ReadonlySet<View> = new Set<View>(['editor', 'settings', 'privacy']);

export interface RememberedBookView {
  view: View;
  /** The open category when `view` is 'category', else null. */
  activeCategory: string | null;
}

const NEW_BOOK_REMEMBERED_VIEW: RememberedBookView = { view: NEW_BOOK_STARTING_VIEW, activeCategory: null };

function rememberedBookViewKey(bookPath: string): string {
  return `${REMEMBERED_BOOK_VIEW_KEY_PREFIX}.${bookPath}`;
}

/** Own keys only, so a stored "constructor" is not taken for a view. */
function isKnownView(candidate: unknown): candidate is View {
  return typeof candidate === 'string' && Object.hasOwn(VIEW_LABELS, candidate);
}

export function isViewRememberedForBook(view: View): boolean {
  return !VIEWS_NEVER_REOPENED_ON.has(view);
}

/** A category hidden from lists is never reopened on, for the same reason as Privacy: the book's
 * first screen must not show what the writer chose to hide. */
export function isCategoryHiddenFromLists(categories: readonly CategoryListing[], categoryName: string | null): boolean {
  return categories.some((category) => category.name === categoryName && category.hidden_in_lists);
}

/** A remembered category the book can reopen on: it still exists and is not hidden from lists. */
export function isCategoryReopenable(categories: readonly CategoryListing[], categoryName: string | null): boolean {
  return categories.some((category) => category.name === categoryName && !category.hidden_in_lists);
}

/** The view `book` reopens on. Anything missing, unknown or unreadable starts on the Notebox. */
export function readRememberedBookView(book: BookInfo | null): RememberedBookView {
  if (!book) return NEW_BOOK_REMEMBERED_VIEW;
  try {
    const parsed = JSON.parse(browserStorage()?.getItem(rememberedBookViewKey(book.path)) ?? 'null') as
      Partial<RememberedBookView> | null;
    const view = parsed?.view;
    if (!isKnownView(view) || !isViewRememberedForBook(view)) return NEW_BOOK_REMEMBERED_VIEW;
    if (view !== 'category') return { view, activeCategory: null };
    // A category view needs its category; without one there is nothing to show.
    return typeof parsed?.activeCategory === 'string' && parsed.activeCategory !== ''
      ? { view, activeCategory: parsed.activeCategory }
      : NEW_BOOK_REMEMBERED_VIEW;
  } catch {
    return NEW_BOOK_REMEMBERED_VIEW;
  }
}

/** Records `view` for the book at `bookPath`; views a book never reopens on are ignored. A category
 * hidden from lists (`categoryHiddenFromLists`) is recorded as the Notebox. */
export function writeRememberedBookView(
  bookPath: string, view: View, activeCategory: string | null, categoryHiddenFromLists = false,
): void {
  if (!isViewRememberedForBook(view)) return;
  const remembered: RememberedBookView = view !== 'category'
    ? { view, activeCategory: null }
    : categoryHiddenFromLists ? NEW_BOOK_REMEMBERED_VIEW : { view, activeCategory };
  try {
    browserStorage()?.setItem(rememberedBookViewKey(bookPath), JSON.stringify(remembered));
  } catch {
    // Quota or privacy-mode refusal: the book just reopens on the Notebox next time.
  }
}
