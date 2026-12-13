// "Pinned" sidebar section: categories the writer pinned (from the category's own header) sit
// above the Tools list, so frequently used ones are one tap away. Renders nothing without pins.

import { useMemo } from 'react';
import type { CategoryListing } from '../types';
import { pinnedCategoryListings, usePinnedCategoryNames } from '../lib/pinnedCategories';
import { SidebarCategoryButton } from './SidebarCategoryButton';

interface SidebarPinnedCategoriesProps {
  bookPath: string | null;
  categories: readonly CategoryListing[];
  categoryNoteCounts: Readonly<Record<string, number>>;
  activeCategoryName: string | null;
  onSelectCategory: (category: CategoryListing) => void;
}

export function SidebarPinnedCategories({
  bookPath, categories, categoryNoteCounts, activeCategoryName, onSelectCategory,
}: SidebarPinnedCategoriesProps) {
  const pinnedNames = usePinnedCategoryNames(bookPath);
  const pinned = useMemo(() => pinnedCategoryListings(pinnedNames, categories), [pinnedNames, categories]);
  if (pinned.length === 0) return null;
  return (
    <>
      <div className="sidebar-section-header" aria-hidden="true">Pinned</div>
      <nav className="sidebar-nav sidebar-pinned-categories" aria-label="Pinned categories">
        {pinned.map((category) => (
          <SidebarCategoryButton
            key={category.name}
            category={category}
            depth={0}
            categoryNoteCounts={categoryNoteCounts}
            isActive={category.name === activeCategoryName}
            onSelect={onSelectCategory}
          />
        ))}
      </nav>
    </>
  );
}
