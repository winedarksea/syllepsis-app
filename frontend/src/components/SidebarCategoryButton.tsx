import type { CSSProperties } from 'react';
import type { CategoryListing } from '../types';
import { Icon } from './Icon';

const CATEGORY_ICON_SIZE = 19;

interface SidebarCategoryButtonProps {
  category: CategoryListing;
  /** Nesting depth in the category tree; pinned entries are always 0. */
  depth: number;
  /** Category name → active notes in it or below it; a name missing here shows no count. */
  categoryNoteCounts: Readonly<Record<string, number>>;
  isActive: boolean;
  onSelect: (category: CategoryListing) => void;
}

function noteCountPhrase(count: number): string {
  return count === 1 ? '1 note' : `${count} notes`;
}

/** One category in the sidebar (tree or pinned list): icon, name and note count. */
export function SidebarCategoryButton({
  category, depth, categoryNoteCounts, isActive, onSelect,
}: SidebarCategoryButtonProps) {
  const label = category.long_name || category.name;
  // Own keys only: a category named `constructor` must not pick up Object.prototype members.
  const count = Object.hasOwn(categoryNoteCounts, category.name) ? categoryNoteCounts[category.name] : undefined;
  return (
    <button
      type="button"
      className={`sidebar-item sidebar-category-item ${isActive ? 'active' : ''}`}
      style={{ '--sidebar-category-depth': depth } as CSSProperties}
      data-depth={depth}
      aria-current={isActive ? 'page' : undefined}
      aria-label={count === undefined ? label : `${label}, ${noteCountPhrase(count)}`}
      onClick={() => onSelect(category)}
    >
      {category.icon
        ? <span className="sidebar-item-icon sidebar-item-emoji" aria-hidden="true">{category.icon}</span>
        : <Icon name="tag" className="sidebar-item-icon" size={CATEGORY_ICON_SIZE} />}
      <span className="sidebar-item-label">{label}</span>
      {count !== undefined && (
        <span className="sidebar-category-count" aria-hidden="true">{count}</span>
      )}
    </button>
  );
}
