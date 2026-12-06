// A confirmation shown at the top of a book's workspace that outlives the view that raised it.
// Needed when the action itself swaps books (Packs "create new book"): the swap remounts the
// workspace and unmounts the raising view, so view-local notice state would be lost.

import { create } from 'zustand';

interface WorkspaceNotice {
  /** The book the notice belongs to; a notice never shows in another book's workspace. */
  bookPath: string;
  message: string;
}

interface WorkspaceNoticeState {
  notice: WorkspaceNotice | null;
  showWorkspaceNotice: (bookPath: string, message: string) => void;
  dismissWorkspaceNotice: () => void;
}

export const useWorkspaceNoticeStore = create<WorkspaceNoticeState>((set) => ({
  notice: null,
  showWorkspaceNotice: (bookPath, message) => set({ notice: { bookPath, message } }),
  dismissWorkspaceNotice: () => set({ notice: null }),
}));
