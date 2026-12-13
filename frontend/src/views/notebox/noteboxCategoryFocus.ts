// "n unplaced notes tagged #x" (Book View ▸ Arrange) opens the Notebox on To place, showing only
// notes tagged #x. The category focus lives here rather than in the Notebox filters so it survives
// the editor round trip of the triage loop and is cleared by one tap on its chip.

import { create } from 'zustand';
import { useStore } from '../../lib/store';
import type { NoteDto } from '../../types';
import type { NoteboxScope } from '../noteboxOptions';
import { writeNoteboxScopePreference } from '../noteboxScopePreference';

interface NoteboxCategoryFocusState {
  /** The book the focus was set in; a focus from another book is never applied. */
  bookPath: string | null;
  category: string | null;
  /** Scope the next Notebox mount opens on, overriding a held or remembered one. Read on mount
   *  and cleared by an effect (not in a state initializer, which StrictMode runs twice). */
  requestedScope: NoteboxScope | null;
}

export const useNoteboxCategoryFocusStore = create<NoteboxCategoryFocusState>(() => ({
  bookPath: null,
  category: null,
  requestedScope: null,
}));

/** Open the Notebox on To place, filtered to notes tagged `category`. */
export function openNoteboxToPlaceForCategory(category: string): void {
  const { book, setView } = useStore.getState();
  if (!book) return;
  writeNoteboxScopePreference(book, 'to_place');
  useNoteboxCategoryFocusStore.setState({ bookPath: book.path, category, requestedScope: 'to_place' });
  setView('unsorted');
}

export function clearNoteboxCategoryFocus(): void {
  useNoteboxCategoryFocusStore.setState({ bookPath: null, category: null, requestedScope: null });
}

export function clearRequestedNoteboxScope(): void {
  useNoteboxCategoryFocusStore.setState({ requestedScope: null });
}

/** The focused category for the open book, or null. */
export function useFocusedNoteboxCategory(): string | null {
  const bookPath = useStore((state) => state.book?.path ?? null);
  return useNoteboxCategoryFocusStore((state) => (
    state.category !== null && state.bookPath === bookPath ? state.category : null
  ));
}

/** The scope a pending focus request asks for, if it belongs to the open book. */
export function peekRequestedNoteboxScope(): NoteboxScope | null {
  const { requestedScope, bookPath } = useNoteboxCategoryFocusStore.getState();
  return requestedScope !== null && bookPath === (useStore.getState().book?.path ?? null) ? requestedScope : null;
}

export function noteMatchesCategoryFocus(note: Pick<NoteDto, 'categories'>, focusedCategory: string | null): boolean {
  return focusedCategory === null || note.categories.includes(focusedCategory);
}
