// Nest the flat category list by `parent`, in the same sibling order the book uses.

/** The fields the tree needs; `CategoryListing` and `Category` both satisfy it. */
export interface CategoryTreeInput {
  name: string;
  parent?: string | null;
  heading_level: number;
}

export interface CategoryTreeNode<CategoryType extends CategoryTreeInput> {
  category: CategoryType;
  /** 0 for a top-level row; +1 per ancestor shown above it. */
  depth: number;
  children: CategoryTreeNode<CategoryType>[];
}

/** Sibling order matches the sort tree (`sort/tree.rs`): heading level, then name compared by
 *  code unit (not locale), so the sidebar lists chapters in the order the book prints them. */
function compareSiblingCategories(left: CategoryTreeInput, right: CategoryTreeInput): number {
  if (left.heading_level !== right.heading_level) return left.heading_level - right.heading_level;
  if (left.name === right.name) return 0;
  return left.name < right.name ? -1 : 1;
}

/**
 * Build the category forest. Unlike the book, which drops categories it cannot reach from a
 * root, the sidebar must list every category it is given, so:
 * - a category whose parent is absent from `categories` (undeclared, or filtered out as hidden)
 *   is shown at the top level;
 * - categories caught in a parent cycle are shown too: the first unplaced one in sibling order
 *   becomes a root and the cycle is cut where it would revisit a category.
 */
export function buildCategoryTree<CategoryType extends CategoryTreeInput>(
  categories: readonly CategoryType[],
): CategoryTreeNode<CategoryType>[] {
  const categoriesByName = new Map<string, CategoryType>();
  for (const category of categories) {
    if (!categoriesByName.has(category.name)) categoriesByName.set(category.name, category);
  }
  const uniqueCategories = [...categoriesByName.values()].sort(compareSiblingCategories);

  const childrenByParentName = new Map<string, CategoryType[]>();
  for (const category of uniqueCategories) {
    const parentName = category.parent;
    if (!parentName || !categoriesByName.has(parentName) || parentName === category.name) continue;
    const siblings = childrenByParentName.get(parentName) ?? [];
    siblings.push(category);
    childrenByParentName.set(parentName, siblings);
  }

  const placedNames = new Set<string>();
  // Iterative pre-order walk, so a deep or cyclic parent chain can't exhaust the call stack.
  const buildSubtree = (rootCategory: CategoryType): CategoryTreeNode<CategoryType> => {
    const rootNode: CategoryTreeNode<CategoryType> = { category: rootCategory, depth: 0, children: [] };
    placedNames.add(rootCategory.name);
    const pending: CategoryTreeNode<CategoryType>[] = [rootNode];
    while (pending.length > 0) {
      const node = pending.pop()!;
      for (const child of childrenByParentName.get(node.category.name) ?? []) {
        if (placedNames.has(child.name)) continue;
        placedNames.add(child.name);
        const childNode = { category: child, depth: node.depth + 1, children: [] };
        node.children.push(childNode);
        pending.push(childNode);
      }
    }
    return rootNode;
  };

  const isTopLevel = (category: CategoryType) =>
    !category.parent || !categoriesByName.has(category.parent) || category.parent === category.name;
  const forest = uniqueCategories.filter(isTopLevel).map(buildSubtree);
  for (const category of uniqueCategories) {
    if (!placedNames.has(category.name)) forest.push(buildSubtree(category));
  }
  return forest;
}

/** The forest in display (pre-order) order; tests and flat consumers use this. */
export function flattenCategoryTree<CategoryType extends CategoryTreeInput>(
  forest: readonly CategoryTreeNode<CategoryType>[],
): CategoryTreeNode<CategoryType>[] {
  const rows: CategoryTreeNode<CategoryType>[] = [];
  const pending = [...forest].reverse();
  while (pending.length > 0) {
    const node = pending.pop()!;
    rows.push(node);
    for (let index = node.children.length - 1; index >= 0; index -= 1) pending.push(node.children[index]);
  }
  return rows;
}
