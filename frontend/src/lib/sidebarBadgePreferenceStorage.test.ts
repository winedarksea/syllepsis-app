import { describe, expect, it } from 'vitest';
import {
  LEGACY_UNSORTED_BADGE_HIDDEN_STORAGE_KEY,
  SIDEBAR_BADGES_HIDDEN_STORAGE_KEY,
  migrateLegacyUnsortedBadgePreference,
} from './sidebarBadgePreferenceStorage';

function createMemoryStorage(initialEntries: Record<string, string> = {}) {
  const entries = new Map(Object.entries(initialEntries));
  return {
    getItem: (key: string) => entries.get(key) ?? null,
    setItem: (key: string, value: string) => { entries.set(key, value); },
    removeItem: (key: string) => { entries.delete(key); },
    snapshot: () => Object.fromEntries(entries),
  };
}

describe('migrateLegacyUnsortedBadgePreference', () => {
  it('copies a legacy value to the renamed key and removes the legacy key', () => {
    const storage = createMemoryStorage({ [LEGACY_UNSORTED_BADGE_HIDDEN_STORAGE_KEY]: 'true' });

    migrateLegacyUnsortedBadgePreference(storage);

    expect(storage.snapshot()).toEqual({ [SIDEBAR_BADGES_HIDDEN_STORAGE_KEY]: 'true' });
  });

  it('leaves storage alone when the renamed key already exists', () => {
    const storage = createMemoryStorage({
      [LEGACY_UNSORTED_BADGE_HIDDEN_STORAGE_KEY]: 'true',
      [SIDEBAR_BADGES_HIDDEN_STORAGE_KEY]: 'false',
    });

    migrateLegacyUnsortedBadgePreference(storage);

    expect(storage.snapshot()).toEqual({
      [LEGACY_UNSORTED_BADGE_HIDDEN_STORAGE_KEY]: 'true',
      [SIDEBAR_BADGES_HIDDEN_STORAGE_KEY]: 'false',
    });
  });

  it('does nothing when no legacy value was ever written', () => {
    const storage = createMemoryStorage({});

    migrateLegacyUnsortedBadgePreference(storage);

    expect(storage.snapshot()).toEqual({});
  });

  it('tolerates the absence of storage entirely', () => {
    expect(() => migrateLegacyUnsortedBadgePreference(null)).not.toThrow();
  });
});
