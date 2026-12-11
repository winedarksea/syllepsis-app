// Persisted "hide sidebar count badges" preference. It was called hideUnsortedBadge when it only
// covered the Unsorted count; the switch now also hides the diagnostics badge, so the key was renamed.

export const SIDEBAR_BADGES_HIDDEN_STORAGE_KEY = 'syllepsis.hideSidebarBadges';
export const LEGACY_UNSORTED_BADGE_HIDDEN_STORAGE_KEY = 'syllepsis.hideUnsortedBadge';

export type SidebarBadgePreferenceStorage = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;

/**
 * Moves a user's choice from the legacy key to the renamed key. It runs on every store load, but
 * the check makes it a one-time copy: once the new key exists, the legacy key is left alone.
 */
export function migrateLegacyUnsortedBadgePreference(storage: SidebarBadgePreferenceStorage | null): void {
  if (!storage) return;
  const legacyValue = storage.getItem(LEGACY_UNSORTED_BADGE_HIDDEN_STORAGE_KEY);
  if (legacyValue === null || storage.getItem(SIDEBAR_BADGES_HIDDEN_STORAGE_KEY) !== null) return;
  storage.setItem(SIDEBAR_BADGES_HIDDEN_STORAGE_KEY, legacyValue);
  storage.removeItem(LEGACY_UNSORTED_BADGE_HIDDEN_STORAGE_KEY);
}
