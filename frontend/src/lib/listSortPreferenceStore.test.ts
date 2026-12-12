import { act, renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { DEFAULT_LIST_SORT_ORDER } from './listSortOrder';
import {
  LIST_SORT_STORAGE_KEYS,
  readListSortPreference,
  useListSortPreference,
  writeListSortPreference,
  type ListSortPreferenceStorage,
} from './listSortPreferenceStore';

function memoryStorage(): ListSortPreferenceStorage & { values: Map<string, string> } {
  const values = new Map<string, string>();
  return {
    values,
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => { values.set(key, value); },
  };
}

afterEach(() => vi.unstubAllGlobals());

describe('list sort preference', () => {
  it('round-trips an order and keeps views separate', () => {
    const storage = memoryStorage();
    writeListSortPreference('notebox', { field: 'title', direction: 'asc' }, storage);
    expect(readListSortPreference('notebox', storage)).toEqual({ field: 'title', direction: 'asc' });
    expect(readListSortPreference('category', storage)).toEqual(DEFAULT_LIST_SORT_ORDER);
    expect([...storage.values.keys()]).toEqual(['syllepsis.listSort.notebox']);
  });

  it('reads invalid stored values as the default', () => {
    const storage = memoryStorage();
    for (const invalid of ['not json', 'null', '"updated"', '{"field":"color","direction":"asc"}', '{"field":"due","direction":"up"}']) {
      storage.values.set(LIST_SORT_STORAGE_KEYS.category, invalid);
      expect(readListSortPreference('category', storage)).toEqual(DEFAULT_LIST_SORT_ORDER);
    }
  });

  it('survives storage that throws', () => {
    const throwingStorage: ListSortPreferenceStorage = {
      getItem: () => { throw new Error('blocked'); },
      setItem: () => { throw new Error('quota'); },
    };
    expect(readListSortPreference('notebox', throwingStorage)).toEqual(DEFAULT_LIST_SORT_ORDER);
    expect(() => writeListSortPreference('notebox', { field: 'due', direction: 'asc' }, throwingStorage)).not.toThrow();
  });

  it('hook reads the saved order and persists changes', () => {
    // The test runner's localStorage is not usable, so the hook sees an in-memory one.
    const storage = memoryStorage();
    vi.stubGlobal('localStorage', storage);
    storage.setItem(LIST_SORT_STORAGE_KEYS.notebox, JSON.stringify({ field: 'created', direction: 'asc' }));
    const { result } = renderHook(() => useListSortPreference('notebox'));
    expect(result.current[0]).toEqual({ field: 'created', direction: 'asc' });
    act(() => result.current[1]({ field: 'completed', direction: 'desc' }));
    expect(result.current[0]).toEqual({ field: 'completed', direction: 'desc' });
    expect(JSON.parse(storage.getItem(LIST_SORT_STORAGE_KEYS.notebox)!)).toEqual({ field: 'completed', direction: 'desc' });
  });

  it('hook re-reads when the view changes and writes under the new view only', () => {
    const storage = memoryStorage();
    vi.stubGlobal('localStorage', storage);
    storage.setItem(LIST_SORT_STORAGE_KEYS.notebox, JSON.stringify({ field: 'title', direction: 'asc' }));
    storage.setItem(LIST_SORT_STORAGE_KEYS.category, JSON.stringify({ field: 'due', direction: 'desc' }));
    const { result, rerender } = renderHook(({ view }) => useListSortPreference(view), {
      initialProps: { view: 'notebox' as 'notebox' | 'category' },
    });
    expect(result.current[0]).toEqual({ field: 'title', direction: 'asc' });
    rerender({ view: 'category' });
    expect(result.current[0]).toEqual({ field: 'due', direction: 'desc' });
    act(() => result.current[1]({ field: 'created', direction: 'asc' }));
    expect(JSON.parse(storage.getItem(LIST_SORT_STORAGE_KEYS.category)!)).toEqual({ field: 'created', direction: 'asc' });
    expect(JSON.parse(storage.getItem(LIST_SORT_STORAGE_KEYS.notebox)!)).toEqual({ field: 'title', direction: 'asc' });
  });
});
