// Notes created with a category page's "New in …", remembered until the writer is back on that
// page. The draft shows the category with a way to remove it (editor/NewNoteCategoryLine), and the
// page points at the new row, or says where the note went when it is not in the list
// (views/useCapturedNotesOnReturn). Memory only: after a restart these are ordinary notes.

import type { NoteDto } from '../types';
import { useStore } from './store';

interface CategoryCapture {
  bookPath: string | null;
  category: string;
}

const capturesByNoteId = new Map<string, CategoryCapture>();

function openBookPath(): string | null {
  return useStore.getState().book?.path ?? null;
}

/** Called with the created note's id, before the editor opens it. */
export function recordCategoryCapture(noteId: string, category: string) {
  capturesByNoteId.set(noteId, { bookPath: openBookPath(), category });
}

/** The category page this note was started from, while the writer has not been back to it. */
export function captureCategoryOf(noteId: string): string | null {
  const capture = capturesByNoteId.get(noteId);
  return capture && capture.bookPath === openBookPath() ? capture.category : null;
}

/** The notes captured in `category`, oldest first, forgetting them: each is reported once. */
export function takeNotesCapturedIn(category: string): string[] {
  const noteIds = [...capturesByNoteId.keys()].filter((noteId) => captureCategoryOf(noteId) === category);
  for (const noteId of noteIds) capturesByNoteId.delete(noteId);
  return noteIds;
}

/** Test isolation only. */
export function forgetAllCategoryCaptures() {
  capturesByNoteId.clear();
}

/** Where the writer finds the note, named as the app names it. Category-hidden and private notes
 * are listed only by the Notebox's Include private filter. */
export function describeWhereNoteIsListed(note: NoteDto): string {
  const lifecycle = note.metadata.lifecycle;
  if (lifecycle?.hidden || categoriesStillHiding(note).length > 0) return 'the Notebox, with Include private on in Filters';
  if (lifecycle?.archived) return 'the Notebox, with Include archived on in Filters';
  if (note.sorted) return 'the book';
  return lifecycle?.reference_only ? 'the Notebox' : 'the Notebox, under To place';
}

/** `hidden_by_categories` is as of the last read or save, so a category removed in the draft since
 * is left out. */
export function categoriesStillHiding(note: NoteDto): string[] {
  return (note.hidden_by_categories ?? []).filter((name) => note.categories.includes(name));
}

/** What to tell a writer who went back to `category` when its list does not show the note they
 * just made there; null when the list shows it. Names the category rather than saying "here": the
 * writer may have moved on before the note was read. */
export function whyCapturedNoteIsNotListed(note: NoteDto, category: string): string | null {
  const where = describeWhereNoteIsListed(note);
  const hidingCategories = categoriesStillHiding(note);
  const lifecycle = note.metadata.lifecycle;
  if (!note.categories.includes(category)) return `Saved without #${category}. The note is in ${where}.`;
  if (hidingCategories.length > 0) {
    const tags = hidingCategories.map((name) => `#${name}`).join(' and ');
    return `Saved, but ${tags} ${hidingCategories.length === 1 ? 'hides its' : 'hide their'} notes from lists. The note is in ${where}.`;
  }
  if (lifecycle?.hidden) return `Saved, but private notes are not listed in #${category}. The note is in ${where}.`;
  if (lifecycle?.archived) return `Saved, but archived notes are not listed in #${category}. The note is in ${where}.`;
  return null;
}
