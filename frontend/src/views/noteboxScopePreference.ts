// The Notebox scope each book was last left on, in localStorage. A missing or unknown value reads
// as the default (Recent): a scope is a view choice and must never block the list.

import type { BookInfo } from '../types';
import { DEFAULT_NOTEBOX_SCOPE, isNoteboxScope, type NoteboxScope } from './noteboxOptions';
import { browserStorage } from '../lib/browserStorage';

const NOTEBOX_SCOPE_KEY_PREFIX = 'syllepsis.noteboxScope';

export function noteboxScopeStorageKey(bookPath: string): string {
  return `${NOTEBOX_SCOPE_KEY_PREFIX}.${bookPath}`;
}

export function readNoteboxScopePreference(book: Pick<BookInfo, 'path'> | null): NoteboxScope {
  if (!book) return DEFAULT_NOTEBOX_SCOPE;
  try {
    const stored = browserStorage()?.getItem(noteboxScopeStorageKey(book.path));
    return isNoteboxScope(stored) ? stored : DEFAULT_NOTEBOX_SCOPE;
  } catch {
    return DEFAULT_NOTEBOX_SCOPE;
  }
}

/** Best effort: a full or blocked storage only means the scope is not remembered next time. */
export function writeNoteboxScopePreference(book: Pick<BookInfo, 'path'> | null, scope: NoteboxScope): void {
  if (!book) return;
  try {
    browserStorage()?.setItem(noteboxScopeStorageKey(book.path), scope);
  } catch {
    // Not remembered; the list itself is unaffected.
  }
}
