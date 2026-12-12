// The open book's cover emoji, shared by the Book View header and the Settings panel so a change
// in Settings shows in the header without a reload. Keyed by book id: a cover loaded for one book
// is never shown for another.

import { useEffect } from 'react';
import { create } from 'zustand';
import { api } from './api';
import { useStore } from './store';

interface BookCoverState {
  /** The book `cover` was loaded or saved for; null before the first load. */
  bookId: string | null;
  cover: string | null;
}

export const useBookCoverStore = create<BookCoverState>(() => ({ bookId: null, cover: null }));

/** Fetch the cover for `bookId` from the book; a result that lands after a book switch is dropped. */
export async function loadBookCover(bookId: string): Promise<string | null> {
  const cover = await api.getBookCover(bookId);
  if (useStore.getState().book?.book_id === bookId) useBookCoverStore.setState({ bookId, cover });
  return cover;
}

/** Save (or clear, with blank input) the cover for `bookId` and share the saved value. */
export async function saveBookCover(bookId: string, cover: string | null): Promise<string | null> {
  const saved = await api.setBookCover(bookId, cover);
  useBookCoverStore.setState({ bookId, cover: saved });
  return saved;
}

/** The cover for `bookId`, loading it once per book. Null while loading, unset, or on error. */
export function useBookCover(bookId: string | null): string | null {
  const loadedFor = useBookCoverStore((state) => state.bookId);
  const cover = useBookCoverStore((state) => state.cover);
  useEffect(() => {
    if (!bookId || loadedFor === bookId) return;
    // A cover is decoration: a failed load leaves the header as it was before covers existed.
    loadBookCover(bookId).catch(() => undefined);
  }, [bookId, loadedFor]);
  return bookId !== null && loadedFor === bookId ? cover : null;
}
