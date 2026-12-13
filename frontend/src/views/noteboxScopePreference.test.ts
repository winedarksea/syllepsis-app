import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { memoryLocalStorage } from './noteboxTestFixtures';
import { noteboxScopeStorageKey, readNoteboxScopePreference, writeNoteboxScopePreference } from './noteboxScopePreference';

beforeEach(() => vi.stubGlobal('localStorage', memoryLocalStorage()));
afterEach(() => vi.unstubAllGlobals());

describe('Notebox scope preference', () => {
  it('starts every book on Recent and remembers each book separately', () => {
    const houseBook = { path: '/books/house' };
    const labBook = { path: '/books/lab' };
    expect(readNoteboxScopePreference(houseBook)).toBe('recent');
    expect(readNoteboxScopePreference(null)).toBe('recent');

    writeNoteboxScopePreference(houseBook, 'to_place');
    expect(readNoteboxScopePreference(houseBook)).toBe('to_place');
    expect(readNoteboxScopePreference(labBook)).toBe('recent');
  });

  it('reads an unknown or retired value as Recent', () => {
    const book = { path: '/books/old' };
    localStorage.setItem(noteboxScopeStorageKey(book.path), 'unsorted');
    expect(readNoteboxScopePreference(book)).toBe('recent');
  });
});
