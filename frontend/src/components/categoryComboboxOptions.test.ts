import { describe, expect, it } from 'vitest';
import {
  buildCategoryComboboxOptions,
  findExactAvailableCategory,
  normaliseCategoryName,
} from './categoryComboboxOptions';

const categories = ['Reading', 'spreadsheets', 'read-later', 'Thread', 'work'];

describe('normaliseCategoryName', () => {
  it('trims and strips one leading #', () => {
    expect(normaliseCategoryName('  #work ')).toBe('work');
    expect(normaliseCategoryName('# work')).toBe('work');
    expect(normaliseCategoryName('##work')).toBe('#work');
    expect(normaliseCategoryName('   ')).toBe('');
  });
});

describe('buildCategoryComboboxOptions', () => {
  it('ranks case-insensitive prefix matches before substring matches', () => {
    const names = buildCategoryComboboxOptions('rea', categories).map((option) => option.name);
    expect(names.slice(0, 4)).toEqual(['read-later', 'Reading', 'spreadsheets', 'Thread']);
  });

  it('offers Create only when the text names no existing category', () => {
    expect(buildCategoryComboboxOptions('work', categories)).toEqual([{ kind: 'existing', name: 'work' }]);
    expect(buildCategoryComboboxOptions('#wor', categories).at(-1)).toEqual({ kind: 'create', name: 'wor' });
    expect(buildCategoryComboboxOptions('', categories).some((option) => option.kind === 'create')).toBe(false);
  });

  it('never offers excluded categories, not even as Create', () => {
    expect(buildCategoryComboboxOptions('work', categories, ['work'])).toEqual([]);
    // Excluded name that is not in the picker list (e.g. a hidden category on the note).
    expect(buildCategoryComboboxOptions('#private', categories, ['private'])).toEqual([]);
  });

  it('suppresses Create when the text matches a known name in another casing', () => {
    expect(buildCategoryComboboxOptions('Work', categories)).toEqual([{ kind: 'existing', name: 'work' }]);
    expect(buildCategoryComboboxOptions('WORK', categories, ['work'])).toEqual([]);
  });

  it('caps existing matches but keeps the Create option', () => {
    const many = Array.from({ length: 20 }, (_, index) => `topic${index}`);
    const options = buildCategoryComboboxOptions('topic', many, [], 3);
    expect(options.map((option) => option.kind)).toEqual(['existing', 'existing', 'existing', 'create']);
  });
});

describe('findExactAvailableCategory', () => {
  it('finds an exact, non-excluded name', () => {
    expect(findExactAvailableCategory(' #work', categories)).toBe('work');
    expect(findExactAvailableCategory('Work', categories)).toBe('work');
    expect(findExactAvailableCategory('work', ['Work', 'work'])).toBe('work');
    expect(findExactAvailableCategory('garden', categories)).toBeUndefined();
    expect(findExactAvailableCategory('work', categories, ['work'])).toBeUndefined();
  });
});
