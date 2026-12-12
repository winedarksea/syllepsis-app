// Kanban board preferences, persisted per book in localStorage. A stored value that is missing or
// malformed falls back field by field to the defaults, so one bad field does not reset the rest.

import type { BookInfo, KanbanColorBy, Priority } from '../types';
import { browserStorage } from './browserStorage';

const KANBAN_PREFS_PREFIX = 'syllepsis.kanbanPrefs';
export const DEFAULT_KANBAN_PRIORITIES: Priority[] = ['standard', 'important', 'core'];

export interface KanbanPrefs {
  selectedCategories: string[];
  selectedPriorities: Priority[];
  showNoStatus: boolean;
  colorBy: KanbanColorBy;
}

export const DEFAULT_KANBAN_PREFS: KanbanPrefs = {
  selectedCategories: [],
  selectedPriorities: DEFAULT_KANBAN_PRIORITIES,
  showNoStatus: true,
  colorBy: 'classification',
};

export function kanbanPrefsKey(book: BookInfo | null): string | null {
  return book ? `${KANBAN_PREFS_PREFIX}.${book.path}` : null;
}

export function readKanbanPrefs(book: BookInfo | null): KanbanPrefs {
  const key = kanbanPrefsKey(book);
  if (!key) return DEFAULT_KANBAN_PREFS;
  try {
    const parsed = JSON.parse(browserStorage()?.getItem(key) ?? 'null') as Partial<KanbanPrefs> | null;
    return {
      selectedCategories: Array.isArray(parsed?.selectedCategories) ? parsed.selectedCategories : [],
      selectedPriorities: Array.isArray(parsed?.selectedPriorities) && parsed.selectedPriorities.length
        ? parsed.selectedPriorities.filter((priority): priority is Priority =>
          DEFAULT_KANBAN_PRIORITIES.includes(priority as Priority))
        : DEFAULT_KANBAN_PRIORITIES,
      showNoStatus: typeof parsed?.showNoStatus === 'boolean' ? parsed.showNoStatus : true,
      colorBy: parsed?.colorBy === 'category' || parsed?.colorBy === 'importance'
        ? parsed.colorBy
        : 'classification',
    };
  } catch {
    return DEFAULT_KANBAN_PREFS;
  }
}

export function writeKanbanPrefs(book: BookInfo | null, prefs: KanbanPrefs) {
  const key = kanbanPrefsKey(book);
  if (key) browserStorage()?.setItem(key, JSON.stringify(prefs));
}
