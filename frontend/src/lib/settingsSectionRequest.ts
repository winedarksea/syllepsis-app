// Opens Settings at one section from elsewhere in the app. Kept out of the main store: it is a
// single hand-over from the link to the Settings view that mounts next.

import { useStore } from './store';

/** Sections that other views link to, by their `SettingsSection.id`. */
export const SETTINGS_SECTION_IDS = Object.freeze({ localSearchApi: 'api' });

let requestedSectionId: string | null = null;

export function openSettingsSection(sectionId: string): void {
  requestedSectionId = sectionId;
  useStore.getState().setView('settings');
}

/** The section Settings should mount on, or null for its usual start. */
export function requestedSettingsSectionId(): string | null {
  return requestedSectionId;
}

/** Called once Settings is showing the section, so a later visit starts as usual. */
export function clearRequestedSettingsSection(): void {
  requestedSectionId = null;
}
