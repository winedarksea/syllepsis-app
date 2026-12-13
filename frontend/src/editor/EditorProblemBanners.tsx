// Banners under the note heading that report a problem and offer the ways out: the last error,
// split placement warnings, an outside change while dirty, table conflicts, and a failed final
// save from an earlier session. Each action keeps the user's text until they choose otherwise.

import { requestConfirmation } from '../lib/confirmDialogStore';
import type { UnsavedEditRecovery } from './unsavedEditRecovery';

export function EditorProblemBanners({
  error,
  errorBannerId,
  pinRelockedWithUnsavedEdits,
  onRequestPinUnlock,
  splitPlacementWarnings,
  onDismissSplitPlacementWarnings,
  noteChangedElsewhereWhileDirty,
  canLoadOutsideVersionAsProposal,
  onKeepEditorVersion,
  onLoadOutsideVersionKeepingMine,
  staleTableConflictShown,
  onReloadTableCellsFromDisk,
  onOverwriteTableWithMyVersion,
  tableLoadError,
  pendingRecovery,
  noteHiddenByPinLock,
  onRestoreUnsavedEditRecovery,
  onDiscardUnsavedEditRecovery,
}: {
  error: string | null;
  /** Lets the save status point at the error that explains "Not saved". */
  errorBannerId: string;
  pinRelockedWithUnsavedEdits: boolean;
  onRequestPinUnlock: () => void;
  splitPlacementWarnings: string[];
  onDismissSplitPlacementWarnings: () => void;
  noteChangedElsewhereWhileDirty: boolean;
  canLoadOutsideVersionAsProposal: boolean;
  onKeepEditorVersion: () => void;
  onLoadOutsideVersionKeepingMine: () => void;
  staleTableConflictShown: boolean;
  onReloadTableCellsFromDisk: () => void;
  onOverwriteTableWithMyVersion: () => void;
  /** Non-null only for a table whose cells could not be read. */
  tableLoadError: string | null;
  pendingRecovery: UnsavedEditRecovery | undefined;
  noteHiddenByPinLock: boolean;
  onRestoreUnsavedEditRecovery: () => void;
  onDiscardUnsavedEditRecovery: () => void;
}) {
  return (
    <>
      {error && (
        <div id={errorBannerId} className="editor-error-banner" role="alert">
          {error}
          {pinRelockedWithUnsavedEdits && (
            <button type="button" className="btn btn--sm editor-banner-action" onClick={onRequestPinUnlock}>
              Unlock to save
            </button>
          )}
        </div>
      )}
      {splitPlacementWarnings.length > 0 && (
        <div className="editor-error-banner" role="status">
          <span>Both notes were saved. {splitPlacementWarnings.join(' ')}</span>
          <button type="button" className="btn btn--sm editor-banner-action" onClick={onDismissSplitPlacementWarnings}>
            Dismiss
          </button>
        </div>
      )}
      {noteChangedElsewhereWhileDirty && (
        <div className="editor-repair-banner" role="alert">
          <span>
            This note was changed outside the editor (for example, an AI result was applied) while you
            had unsaved changes. Your text is kept here; saving is paused until you choose.
          </span>
          <button type="button" className="btn btn--sm" onClick={onKeepEditorVersion}>Keep my version</button>
          {canLoadOutsideVersionAsProposal && (
            <button type="button" className="btn btn--sm" onClick={onLoadOutsideVersionKeepingMine}>
              Load new version (mine saved as a proposal)
            </button>
          )}
        </div>
      )}
      {staleTableConflictShown && (
        <div className="editor-error-banner" role="alert">
          <span>
            The table changed on disk since it was loaded, so your cell edits were not saved.
          </span>
          <button type="button" onClick={onReloadTableCellsFromDisk}>
            Reload table (discard my cell edits)
          </button>
          <button type="button" onClick={onOverwriteTableWithMyVersion}>Overwrite with my version</button>
        </div>
      )}
      {tableLoadError !== null && (
        <div className="editor-error-banner" role="alert">
          The table data could not be loaded ({tableLoadError}). It is read-only so the file on disk
          is not overwritten; reopen the note to try again.
        </div>
      )}
      {pendingRecovery && (
        <div className="editor-repair-banner" role="alert">
          <span>
            Your last changes to this note could not be saved ({pendingRecovery.failureMessage}).
            {pendingRecovery.body === null && ' Only the title and summary could be kept.'}
          </span>
          {noteHiddenByPinLock ? (
            // Restored text in a hidden note would be saved as an "unlocked: false" DTO, which
            // core answers by keeping the stored ciphertext: the restore would vanish.
            <button type="button" className="btn btn--sm" onClick={onRequestPinUnlock}>Unlock to restore</button>
          ) : (
            <button type="button" className="btn btn--sm" onClick={onRestoreUnsavedEditRecovery}>Restore unsaved changes</button>
          )}
          <button
            type="button"
            className="btn btn--sm"
            onClick={async () => {
              const confirmed = await requestConfirmation({
                message: 'Discard the unsaved changes? This cannot be undone.',
                confirmLabel: 'Discard',
                destructive: true,
              });
              if (confirmed) onDiscardUnsavedEditRecovery();
            }}
          >
            Discard
          </button>
        </div>
      )}
    </>
  );
}
