// Tasks view preferences, persisted per book in localStorage. A stored value that is missing or
// malformed falls back field by field to the defaults, so one bad field does not reset the rest.

import { browserStorage } from '../../lib/browserStorage';
import type { BookInfo, Priority, TaskListScope } from '../../types';
import { TASK_PRIORITIES } from './taskModel';

const TASK_PREFERENCES_STORAGE_PREFIX = 'syllepsis.taskPrefs';

export type TasksLayout = 'list' | 'board';

export interface TaskPreferences {
  /** `tasks`: to-dos and notes with a status. `all_notes` adds every other visible note. */
  scope: TaskListScope;
  layout: TasksLayout;
  /** Empty means every category. */
  selectedCategories: string[];
  /** Never empty: clearing every importance would hide every task. */
  selectedPriorities: Priority[];
}

export const DEFAULT_TASK_PREFERENCES: TaskPreferences = {
  scope: 'tasks',
  layout: 'board',
  selectedCategories: [],
  selectedPriorities: TASK_PRIORITIES,
};

/** Filter groups (scope, categories, importance) changed from their defaults: the header badge. */
export function changedTaskFilterGroupCount(preferences: TaskPreferences, effectiveSelectedCategories: string[]): number {
  const allPrioritiesSelected = preferences.selectedPriorities.length === TASK_PRIORITIES.length;
  return [
    preferences.scope !== DEFAULT_TASK_PREFERENCES.scope,
    effectiveSelectedCategories.length > 0,
    !allPrioritiesSelected,
  ].filter(Boolean).length;
}

export function taskPreferencesStorageKey(book: BookInfo | null): string | null {
  return book ? `${TASK_PREFERENCES_STORAGE_PREFIX}.${book.path}` : null;
}

function validPriorities(value: unknown): Priority[] {
  if (!Array.isArray(value)) return DEFAULT_TASK_PREFERENCES.selectedPriorities;
  const priorities = TASK_PRIORITIES.filter((priority) => value.includes(priority));
  return priorities.length > 0 ? priorities : DEFAULT_TASK_PREFERENCES.selectedPriorities;
}

export function readTaskPreferences(book: BookInfo | null): TaskPreferences {
  const key = taskPreferencesStorageKey(book);
  if (!key) return DEFAULT_TASK_PREFERENCES;
  try {
    const parsed = JSON.parse(browserStorage()?.getItem(key) ?? 'null') as Partial<Record<keyof TaskPreferences, unknown>> | null;
    return {
      scope: parsed?.scope === 'all_notes' ? 'all_notes' : 'tasks',
      layout: parsed?.layout === 'list' ? 'list' : 'board',
      selectedCategories: Array.isArray(parsed?.selectedCategories)
        ? parsed.selectedCategories.filter((name): name is string => typeof name === 'string')
        : [],
      selectedPriorities: validPriorities(parsed?.selectedPriorities),
    };
  } catch {
    return DEFAULT_TASK_PREFERENCES;
  }
}

/** Applies `changes` over `current`, keeps importance non-empty, persists and returns the result. */
export function writeTaskPreferences(
  book: BookInfo | null,
  current: TaskPreferences,
  changes: Partial<TaskPreferences>,
): TaskPreferences {
  const next = { ...current, ...changes };
  next.selectedPriorities = validPriorities(next.selectedPriorities);
  const key = taskPreferencesStorageKey(book);
  if (key) browserStorage()?.setItem(key, JSON.stringify(next));
  return next;
}
