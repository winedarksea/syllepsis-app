// "Pin to sidebar" / "Unpin from sidebar" for the open category's header actions. Pins are per
// book (lib/pinnedCategories); the sidebar's Pinned section shows them above Tools.

import { usePinnedCategoriesStore, usePinnedCategoryNames } from '../lib/pinnedCategories';
import { useStore } from '../lib/store';
import type { OverflowMenuItem } from '../components/OverflowMenu';

/** The header action for `categoryName`, or null when no book or category is open. */
export function useCategoryPinAction(categoryName: string | null): OverflowMenuItem | null {
  const bookPath = useStore((state) => state.book?.path ?? null);
  const pinnedNames = usePinnedCategoryNames(bookPath);
  const setCategoryPinned = usePinnedCategoriesStore((state) => state.setCategoryPinned);
  if (bookPath === null || !categoryName) return null;
  const pinned = pinnedNames.includes(categoryName);
  return {
    key: 'pin',
    label: pinned ? 'Unpin from sidebar' : 'Pin to sidebar',
    icon: 'push_pin',
    title: pinned ? 'Remove this category from the sidebar’s Pinned list' : 'Show this category under Pinned, above Tools',
    onSelect: () => setCategoryPinned(bookPath, categoryName, !pinned),
  };
}
