// Unfinished merge previews, keyed by target note id, so the user's edited merge text outlives
// the preview dialog. The dialog lives inside the noteId-keyed editor; anything that navigates
// away (a link, a shortcut, a sync reload) unmounts it, and reopening the target restores the
// preview from here. Only previews with edits are kept: an untouched draft is cheap to re-prepare.
// In memory for the session, like the editor's own in-flight state.
// Merge refuses PIN-locked notes today. If it ever allows them, this store must not keep their
// decrypted text (edited fields or an applied AI draft) past the PIN session: drop such entries
// on relock or never save them.

import { create } from 'zustand';
import type { MergeDraft, MergeNotesRequest } from '../../types';
import type { MergeConflictNotice, MergeEditableFields } from './mergeDraftReconcile';

export interface PendingMergePreview {
  request: MergeNotesRequest;
  draft: MergeDraft;
  edited: MergeEditableFields;
  conflictNotice: MergeConflictNotice | null;
  /** Conflict fields still awaiting an explicit "keep mine". */
  unconfirmedConflictFields: (keyof MergeEditableFields)[];
}

interface MergePreviewDraftState {
  pendingByTargetId: Record<string, PendingMergePreview>;
  savePendingMergePreview: (pending: PendingMergePreview) => void;
  clearPendingMergePreview: (targetNoteId: string) => void;
}

export const useMergePreviewDraftStore = create<MergePreviewDraftState>((set) => ({
  pendingByTargetId: {},
  savePendingMergePreview: (pending) => set((state) => ({
    pendingByTargetId: { ...state.pendingByTargetId, [pending.request.target_note_id]: pending },
  })),
  clearPendingMergePreview: (targetNoteId) => set((state) => {
    if (!(targetNoteId in state.pendingByTargetId)) return state;
    const { [targetNoteId]: _cleared, ...rest } = state.pendingByTargetId;
    return { pendingByTargetId: rest };
  }),
}));

/** The pending preview for `request`, if one exists for the same target and sources. */
export function pendingMergePreviewFor(request: MergeNotesRequest): PendingMergePreview | null {
  const pending = useMergePreviewDraftStore.getState().pendingByTargetId[request.target_note_id];
  if (!pending) return null;
  const sameSources = pending.request.source_note_ids.join('\n') === request.source_note_ids.join('\n');
  return sameSources ? pending : null;
}
