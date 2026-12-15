// Opens the other side of a handoff (the follow-up, or the task it continues). That note may have
// been merged, trashed or deleted since the handoff was recorded, so its state is checked first:
// a trashed or deleted one is explained instead of opened. A PIN-locked one opens in the editor,
// which asks for the PIN; no title is shown here, so nothing about it leaks.

import { api } from '../../lib/api';
import { useStore } from '../../lib/store';
import { showErrorToast, showToast } from '../../lib/toastStore';

export type LinkedTaskRole = 'follow-up' | 'original task';

export async function openLinkedTask(noteId: string, role: LinkedTaskRole, openNote: (noteId: string) => void): Promise<void> {
  try {
    const resolvedNoteId = await api.resolveNoteLink(noteId);
    if (resolvedNoteId === null) {
      showToast({ kind: 'info', message: `The ${role} is no longer in this book.` });
      return;
    }
    const note = await api.getNote(resolvedNoteId);
    if (note.metadata.lifecycle?.marked_for_deletion_at) {
      showToast({
        kind: 'info',
        message: `The ${role} is in the Trash.`,
        action: { label: 'Open Trash', onAction: () => useStore.getState().setView('trash') },
      });
      return;
    }
    openNote(resolvedNoteId);
  } catch (error) {
    showErrorToast(error, `Could not open the ${role}`);
  }
}
