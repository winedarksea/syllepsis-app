// Keeps the open book's "last view" current (lib/rememberedBookView). Mounted once by the
// workspace, which App keys by book path, so it lives exactly as long as one open book.

import { useEffect } from 'react';
import { trailWithViewStopReplaced } from './readingTrail';
import {
  NEW_BOOK_STARTING_VIEW, isCategoryHiddenFromLists, isCategoryReopenable, writeRememberedBookView,
} from './rememberedBookView';
import { useStore } from './store';

/** Once the book's categories are known: if it reopened on a category it cannot show (renamed,
 * deleted or hidden while the book was closed), move to the Notebox. The category may already sit
 * behind an open note ("Open in that book" opens the note before the categories load), so a
 * category stop on the reading trail is redirected too; Back must not land on it. */
function leaveUnreopenableCategory(): void {
  const { view, activeCategory, categories, readingTrail } = useStore.getState();
  if (activeCategory === null || isCategoryReopenable(categories, activeCategory)) return;
  const trailWithoutCategory = trailWithViewStopReplaced(readingTrail, 'category', NEW_BOOK_STARTING_VIEW);
  if (view !== 'category' && trailWithoutCategory === readingTrail) return;
  useStore.setState({
    activeCategory: null,
    readingTrail: trailWithoutCategory,
    ...(view === 'category' ? { view: NEW_BOOK_STARTING_VIEW } : {}),
  });
}

export function useRememberLastBookView(): void {
  useEffect(() => {
    const bookAtMount = useStore.getState().book;
    if (!bookAtMount) return undefined;
    let reopenedCategoryChecked = false;
    return useStore.subscribe((state, previous) => {
      // A book swap (import-as-book, "Open in that book") must not file the new book's view
      // under this book; the next workspace records for its own book.
      if (state.book?.path !== bookAtMount.path || previous.book?.path !== bookAtMount.path) return;
      if (state.view !== previous.view || state.activeCategory !== previous.activeCategory) {
        writeRememberedBookView(
          bookAtMount.path, state.view, state.activeCategory,
          isCategoryHiddenFromLists(state.categories, state.activeCategory),
        );
      }
      // Checked once, against the first category list this book loads, whatever view is showing
      // by then; a category deleted later from its own view is that view's business.
      if (!reopenedCategoryChecked && state.sidebarSummaryLoaded) {
        reopenedCategoryChecked = true;
        leaveUnreopenableCategory();
      }
    });
  }, []);
}
