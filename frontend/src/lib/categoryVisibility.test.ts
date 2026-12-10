import { describe, expect, it } from 'vitest';
import { categoriesForPickers } from './categoryVisibility';

const listing = (name: string, hiddenInLists: boolean) => ({
  name, long_name: name, heading_level: 1, hidden_in_lists: hiddenInLists,
});

describe('categoriesForPickers', () => {
  it('drops categories hidden from lists but keeps the names the caller must show', () => {
    const categories = [listing('garden', false), listing('journal', true), listing('dreams', true)];
    expect(categoriesForPickers(categories).map((c) => c.name)).toEqual(['garden']);
    expect(categoriesForPickers(categories, ['dreams']).map((c) => c.name)).toEqual(['garden', 'dreams']);
  });
});
