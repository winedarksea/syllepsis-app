import { useMemo, useState, type CSSProperties } from 'react';
import type { CategoryListing } from '../types';
import { buildCategoryTree, type CategoryTreeNode } from '../lib/categoryTree';
import { Icon } from './Icon';

interface SidebarCategoryTreeProps {
  categories: readonly CategoryListing[];
  /** Category name → active notes in it or below it; a name missing here shows no count. */
  categoryNoteCounts: Readonly<Record<string, number>>;
  /** The open category, or null when no category view is showing. */
  activeCategoryName: string | null;
  onSelectCategory: (category: CategoryListing) => void;
}

function noteCountPhrase(count: number): string {
  return count === 1 ? '1 note' : `${count} notes`;
}

/** Sidebar category list, nested by parent in book order, with each category's note count. */
export function SidebarCategoryTree({
  categories,
  categoryNoteCounts,
  activeCategoryName,
  onSelectCategory,
}: SidebarCategoryTreeProps) {
  const [showHiddenCategories, setShowHiddenCategories] = useState(false);
  const hiddenCategoryCount = categories.filter((category) => category.hidden_in_lists).length;

  // A hidden category (itself or through an ancestor) stays out of the list unless it is open or
  // "Show hidden" is on; that toggle is how a hidden category is found to un-hide. A shown child
  // of a left-out parent moves to the top level (see buildCategoryTree).
  const categoryForest = useMemo(() => buildCategoryTree(categories.filter((category) =>
    showHiddenCategories || !category.hidden_in_lists || category.name === activeCategoryName,
  )), [categories, showHiddenCategories, activeCategoryName]);

  const renderNode = (node: CategoryTreeNode<CategoryListing>) => {
    const { category } = node;
    const label = category.long_name || category.name;
    // Own keys only: a category named `constructor` must not pick up Object.prototype members.
    const count = Object.hasOwn(categoryNoteCounts, category.name) ? categoryNoteCounts[category.name] : undefined;
    const isActive = category.name === activeCategoryName;
    return (
      <li key={category.name} className="sidebar-category-node">
        <button
          type="button"
          className={`sidebar-item sidebar-category-item ${isActive ? 'active' : ''}`}
          style={{ '--sidebar-category-depth': node.depth } as CSSProperties}
          data-depth={node.depth}
          aria-current={isActive ? 'page' : undefined}
          aria-label={count === undefined ? label : `${label}, ${noteCountPhrase(count)}`}
          onClick={() => onSelectCategory(category)}
        >
          {category.icon
            ? <span className="sidebar-item-icon sidebar-item-emoji" aria-hidden="true">{category.icon}</span>
            : <Icon name="tag" className="sidebar-item-icon" size={19} />}
          <span className="sidebar-item-label">{label}</span>
          {count !== undefined && (
            <span className="sidebar-category-count" aria-hidden="true">{count}</span>
          )}
        </button>
        {node.children.length > 0 && (
          <ul className="sidebar-category-children">{node.children.map(renderNode)}</ul>
        )}
      </li>
    );
  };

  return (
    <nav className="sidebar-categories" aria-label="Categories">
      {categoryForest.length > 0 && (
        <ul className="sidebar-category-tree">{categoryForest.map(renderNode)}</ul>
      )}
      {categories.length === 0 && (
        <span className="sidebar-empty">No categories yet</span>
      )}
      {hiddenCategoryCount > 0 && (
        <button
          type="button"
          className="sidebar-show-hidden"
          onClick={() => setShowHiddenCategories((shown) => !shown)}
          aria-pressed={showHiddenCategories}
        >
          {showHiddenCategories ? 'Hide hidden categories' : `Show hidden (${hiddenCategoryCount})`}
        </button>
      )}
    </nav>
  );
}
