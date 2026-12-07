// After a note save, the sidebar's category list changes only if the saved note names a category
// the list lacks (core declares it). Refetching after every autosave re-scanned every note file
// and held the book lock for seconds on a low-end phone.

import { api } from './api';
import { useStore } from './store';
import type { NoteDto } from '../types';

/** Every category name the note references: its tags, and the category it opens, if any. */
export function categoryNamesReferencedByNote(note: NoteDto): string[] {
  const names = [...note.categories];
  const priorTarget = note.prior?.target;
  if (priorTarget && 'category' in priorTarget) names.push(priorTarget.category);
  return names.filter((name) => name.trim() !== '');
}

/** Pass the note as the backend returned it from the save, so body hashtags are included. */
export function refreshCategoriesIfNoteNamesNewOne(savedNote: NoteDto): void {
  const { categories } = useStore.getState();
  const knownCategoryNames = new Set(categories.map((category) => category.name));
  const namesNewCategory = categoryNamesReferencedByNote(savedNote).some((name) => !knownCategoryNames.has(name));
  if (!namesNewCategory) return;
  api.allCategories().then((fresh) => useStore.getState().setCategories(fresh)).catch(() => {});
}
