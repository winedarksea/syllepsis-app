import type { StyleCard } from '../types';

// Leaving Style Cards through the sidebar (or any other view change) unmounts the editor
// without asking: views change from too many places to guard each one. The view stashes an
// unsaved draft here as it unmounts and reopens it on return. Keyed by book so a draft never
// reappears, and gets saved, in a different book. Memory only: like other in-progress UI state
// it does not survive a restart.
export type UnsavedStyleCardDraft = {
  bookPath: string;
  // The card as it was when editing began; the draft is "unsaved" relative to this.
  editedCard: StyleCard;
  draft: StyleCard;
};

let stashedDraft: UnsavedStyleCardDraft | null = null;

export function stashUnsavedStyleCardDraft(draft: UnsavedStyleCardDraft) {
  stashedDraft = draft;
}

/** Hands the stashed draft for this book to the caller, at most once. */
export function takeUnsavedStyleCardDraft(bookPath: string): UnsavedStyleCardDraft | null {
  const draft = stashedDraft;
  stashedDraft = null;
  return draft && draft.bookPath === bookPath ? draft : null;
}
