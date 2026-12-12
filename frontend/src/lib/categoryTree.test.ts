import { describe, expect, it } from 'vitest';
import { buildCategoryTree, flattenCategoryTree, type CategoryTreeInput } from './categoryTree';

const category = (name: string, parent: string | null = null, headingLevel = 1): CategoryTreeInput => ({
  name, parent, heading_level: headingLevel,
});

const flatRows = (categories: CategoryTreeInput[]) =>
  flattenCategoryTree(buildCategoryTree(categories)).map((node) => `${node.depth}:${node.category.name}`);

describe('buildCategoryTree', () => {
  it('nests children under parents, siblings by (heading_level, name) like the sort tree', () => {
    expect(flatRows([
      category('zoo'),
      category('lighting', 'house', 2),
      category('attic', 'house', 3),
      category('house'),
      category('bulbs', 'lighting', 2),
      category('apple', null, 2),
    ])).toEqual(['0:house', '1:lighting', '2:bulbs', '1:attic', '0:zoo', '0:apple']);
  });

  it('lists a category whose parent is missing at the top level', () => {
    expect(flatRows([category('child', 'undeclared'), category('alpha')])).toEqual(['0:alpha', '0:child']);
  });

  it('keeps every category of a parent cycle, cutting the loop', () => {
    expect(flatRows([category('b', 'a'), category('a', 'b'), category('self', 'self')]))
      .toEqual(['0:self', '0:a', '1:b']);
  });

  it('handles a deep chain without recursion limits', () => {
    const chain = Array.from({ length: 5000 }, (_, index) => category(`c${index}`, index === 0 ? null : `c${index - 1}`));
    const rows = flattenCategoryTree(buildCategoryTree(chain));
    expect(rows).toHaveLength(5000);
    expect(rows[4999].depth).toBe(4999);
  });
});
