import { beforeEach, describe, expect, it, vi } from 'vitest';
import { stubInMemoryLocalStorage } from '../../lib/localStorageTestStub';
import { nextPackVersion, packIdProblem, readSavedPacks, rememberSavedPack, suggestPackId, suggestPackIdentity } from './packIdentity';

const FIELD_HANDBOOK = { id: 'handbook-2024', name: 'Field handbook', version: '1.0.9', description: '', wholeBook: false, categories: ['soil'] };

beforeEach(() => stubInMemoryLocalStorage(vi.stubGlobal));

describe('pack identity', () => {
  it.each([
    ['Field handbook', 'field-handbook'],
    ['  Café & Crème!  ', 'cafe-creme'],
    ['한국어 노트', '한국어-노트'],
    ['../..', 'pack'],
  ])('suggests a file-safe id for %j', (name, id) => {
    expect(suggestPackId(name)).toBe(id);
    expect(packIdProblem(suggestPackId(name))).toBeNull();
  });

  it('raises only a version that ends in a number', () => {
    expect(nextPackVersion('1.0.9')).toBe('1.0.10');
    expect(nextPackVersion('draft')).toBe('draft');
  });

  it('refuses ids core would refuse', () => {
    for (const id of ['', '  ', '..', 'a/b', 'a\\b', 'c:x']) expect(packIdProblem(id)).not.toBeNull();
  });

  it('keeps a saved pack’s id for its next version, per book', () => {
    rememberSavedPack('book-1', FIELD_HANDBOOK);
    expect(suggestPackIdentity('field handbook ', readSavedPacks('book-1'))).toEqual({ id: 'handbook-2024', version: '1.0.10' });
    expect(suggestPackIdentity('Other', readSavedPacks('book-1'))).toEqual({ id: 'other', version: '1.0.0' });
    expect(readSavedPacks('book-2')).toEqual([]);
  });

  it('lists a pack once, latest first, and ignores unreadable storage', () => {
    rememberSavedPack('book-1', FIELD_HANDBOOK);
    rememberSavedPack('book-1', { ...FIELD_HANDBOOK, id: 'other' });
    rememberSavedPack('book-1', { ...FIELD_HANDBOOK, version: '2.0.0' });
    expect(readSavedPacks('book-1').map((pack) => `${pack.id} ${pack.version}`)).toEqual(['handbook-2024 2.0.0', 'other 1.0.9']);
    localStorage.setItem('syllepsis.savedPacks.book-1', '{oops');
    expect(readSavedPacks('book-1')).toEqual([]);
  });
});
