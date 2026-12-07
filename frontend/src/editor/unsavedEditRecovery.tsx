/* eslint-disable react-refresh/only-export-components -- store + its one notice component */
// Keeps the text of an editor whose final save failed after it unmounted (switching views or
// notes mid-edit). The editor is gone by the time the save settles, so without this the typed
// text would vanish with no error anywhere. Held in memory only: a PIN-locked note's plaintext
// must never be written to disk unencrypted. The note's editor offers to restore it on reopen.

import { create } from 'zustand';
import { useStore } from '../lib/store';
import { requestConfirmation } from '../lib/confirmDialogStore';
import './UnsavedEditNotice.css';

export interface UnsavedEditRecovery {
  noteId: string;
  failureMessage: string;
  title: string;
  summary: string;
  /** Markdown, a table's CSV (see isTableCsv), or null when the body is not recoverable here
   *  (drawings; lifecycle-locked notes, whose body edits are already a local draft). */
  body: string | null;
  isTableCsv: boolean;
}

interface UnsavedEditRecoveryState {
  recoveriesByNoteId: Record<string, UnsavedEditRecovery>;
  recordFailedFinalSave: (recovery: UnsavedEditRecovery) => void;
  discardRecovery: (noteId: string) => void;
}

export const useUnsavedEditRecoveryStore = create<UnsavedEditRecoveryState>((set) => ({
  recoveriesByNoteId: {},
  recordFailedFinalSave: (recovery) => set((state) => ({
    recoveriesByNoteId: { ...state.recoveriesByNoteId, [recovery.noteId]: recovery },
  })),
  discardRecovery: (noteId) => set((state) => {
    const remaining = { ...state.recoveriesByNoteId };
    delete remaining[noteId];
    return { recoveriesByNoteId: remaining };
  }),
}));

/** App-wide notice for failed final saves, shown wherever the user navigated to. */
export function UnsavedEditNotice() {
  const recoveries = useUnsavedEditRecoveryStore((state) => state.recoveriesByNoteId);
  const discardRecovery = useUnsavedEditRecoveryStore((state) => state.discardRecovery);
  const openEditor = useStore((state) => state.openEditor);
  const editingNoteId = useStore((state) => state.editingNoteId);
  // The open editor shows its own restore banner for its note.
  const pending = Object.values(recoveries).filter((recovery) => recovery.noteId !== editingNoteId);
  if (pending.length === 0) return null;
  return (
    <div className="unsaved-edit-notice" role="alert">
      {pending.map((recovery) => (
        <div key={recovery.noteId} className="unsaved-edit-notice-card">
          <span>
            Changes to “{recovery.title || 'untitled note'}” could not be saved: {recovery.failureMessage}
          </span>
          <div className="unsaved-edit-notice-actions">
            <button onClick={() => openEditor(recovery.noteId, 'edit')}>Open to restore</button>
            <button
              onClick={async () => {
                const confirmed = await requestConfirmation({
                  message: 'Discard the unsaved changes? This cannot be undone.',
                  confirmLabel: 'Discard',
                  destructive: true,
                });
                if (confirmed) discardRecovery(recovery.noteId);
              }}
            >
              Discard
            </button>
          </div>
        </div>
      ))}
    </div>
  );
}
