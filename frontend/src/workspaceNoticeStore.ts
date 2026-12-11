// A confirmation shown at the top of a book's workspace that outlives the view that raised it.
// Needed when the action itself swaps books (Packs "create new book"): the swap remounts the
// workspace and unmounts the raising view, so view-local notice state would be lost.

import { create } from 'zustand';

interface WorkspaceNotice {
  /** The book the notice belongs to; a notice never shows in another book's workspace. */
  bookPath: string;
  message: string;
  /** Set when the notice is about one note; it is cleared once a different note loads. */
  noteId?: string;
}

interface WorkspaceNoticeState {
  notice: WorkspaceNotice | null;
  showWorkspaceNotice: (bookPath: string, message: string, noteId?: string) => void;
  dismissWorkspaceNotice: () => void;
  /** Drops a notice tagged with a note other than `loadedNoteId`; untagged notices stay. */
  clearNoticeForOtherNote: (loadedNoteId: string) => void;
}

export const useWorkspaceNoticeStore = create<WorkspaceNoticeState>((set) => ({
  notice: null,
  showWorkspaceNotice: (bookPath, message, noteId) => set({ notice: { bookPath, message, noteId } }),
  dismissWorkspaceNotice: () => set({ notice: null }),
  clearNoticeForOtherNote: (loadedNoteId) => set((state) => {
    const taggedNoteId = state.notice?.noteId;
    if (taggedNoteId === undefined || taggedNoteId === loadedNoteId) return state;
    return { notice: null };
  }),
}));
