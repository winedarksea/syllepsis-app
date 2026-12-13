// Keeps the open book's "last view" current (lib/rememberedBookView). Mounted once by the
// workspace, which App keys by book path, so it lives exactly as long as one open book.

import { useEffect } from 'react';
import { NEW_BOOK_STARTING_VIEW, writeRememberedBookView } from './rememberedBookView';
import { useStore } from './store';

/** True while the book reopened on a category that no longer exists (renamed, deleted, or
 * removed by a sync while the book was closed): there is nothing to show there. */
function reopenedOnMissingCategory(): boolean {
  const { view, activeCategory, categories, sidebarSummaryLoaded } = useStore.getState();
  return sidebarSummaryLoaded && view === 'category'
    && !categories.some((category) => category.name === activeCategory);
}

export function useRememberLastBookView(): void {
  useEffect(() => {
    const bookAtMount = useStore.getState().book;
    if (!bookAtMount) return undefined;
    let missingCategoryChecked = false;
    return useStore.subscribe((state, previous) => {
      // A book swap (import-as-book, "Open in that book") must not file the new book's view
      // under this book; the next workspace records for its own book.
      if (state.book?.path !== bookAtMount.path || previous.book?.path !== bookAtMount.path) return;
      if (state.view !== previous.view || state.activeCategory !== previous.activeCategory) {
        writeRememberedBookView(bookAtMount.path, state.view, state.activeCategory);
      }
      // Checked once, against the first category list this book loads; a category deleted later
      // from its own view is that view's business.
      if (!missingCategoryChecked && state.sidebarSummaryLoaded) {
        missingCategoryChecked = true;
        if (reopenedOnMissingCategory()) {
          state.setActiveCategory(null);
          state.setView(NEW_BOOK_STARTING_VIEW);
        }
      }
    });
  }, []);
}
