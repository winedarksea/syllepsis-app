import { useCallback, useMemo } from 'react';
import { useStore } from '../../lib/store';

/** A category's display name (its long name, else its name), from the sidebar's category list. */
export function useCategoryLabel(): (categoryName: string) => string {
  const categories = useStore((state) => state.categories);
  const longNameByName = useMemo(
    () => new Map(categories.map((category) => [category.name, category.long_name || category.name])),
    [categories],
  );
  return useCallback((categoryName: string) => longNameByName.get(categoryName) ?? categoryName, [longNameByName]);
}
