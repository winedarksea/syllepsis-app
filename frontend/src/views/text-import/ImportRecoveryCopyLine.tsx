// Under the text box: a long paste is only in memory until it is imported, so offer to keep a copy
// on this device, and offer an earlier copy back while the box is empty.

import { requestConfirmation } from '../../lib/confirmDialogStore';
import { formatDateTime } from '../../lib/formatDate';
import { useImportRecoveryCopy } from './useImportRecoveryCopy';

/** Below this a paste is quickly made again; about twenty pages. */
export const LONG_PASTE_CHARACTERS = 40_000;

interface ImportRecoveryCopyLineProps {
  sourceText: string;
  /** The file is its own copy. */
  sourceTextIsFromFile: boolean;
  onRestore: (sourceText: string) => void;
  disabled: boolean;
}

export function ImportRecoveryCopyLine({ sourceText, sourceTextIsFromFile, onRestore, disabled }: ImportRecoveryCopyLineProps) {
  const { copy, working, error, keepCopy, deleteCopy } = useImportRecoveryCopy();
  const boxIsEmpty = sourceText.trim() === '';
  const copyIsCurrent = copy !== null && copy.source_text === sourceText;
  const offersToKeep = !copyIsCurrent && !sourceTextIsFromFile && sourceText.length >= LONG_PASTE_CHARACTERS;
  if (!copy && !offersToKeep && !error) return null;

  const keep = async () => {
    // The only other place that text exists may be this copy.
    if (copy && !sourceText.includes(copy.source_text) && !(await requestConfirmation({
      message: `Replace the recovery copy from ${formatDateTime(copy.saved_at)}? It holds different text.`,
      confirmLabel: 'Replace copy', destructive: true,
    }))) return;
    await keepCopy(sourceText);
  };
  const remove = async () => {
    if (!copyIsCurrent && !(await requestConfirmation({
      message: 'Delete the recovery copy? Its text may not be anywhere else.', confirmLabel: 'Delete copy', destructive: true,
    }))) return;
    await deleteCopy();
  };

  return (
    <div className="ti-recovery-copy" role="group" aria-label="Recovery copy">
      <p className="ti-form__hint" role="status">
        {offersToKeep
          ? 'Until you import it, this long paste is kept only while the app is open.'
          : copyIsCurrent
            ? 'A recovery copy is on this device, outside the book. It is not synced.'
            : copy && `A recovery copy from ${formatDateTime(copy.saved_at)} is on this device.`}
      </p>
      <div className="ti-recovery-copy__actions">
        {offersToKeep && (
          <button type="button" className="btn btn--sm" disabled={working} onClick={() => void keep()}>
            {working ? 'Saving…' : copy ? 'Update recovery copy' : 'Keep a recovery copy'}
          </button>
        )}
        {copy && boxIsEmpty && (
          <button type="button" className="btn btn--sm" disabled={disabled || working} onClick={() => onRestore(copy.source_text)}>
            Restore text
          </button>
        )}
        {copy && !offersToKeep && (
          <button type="button" className="btn btn--ghost btn--sm" disabled={working} onClick={() => void remove()}>Delete copy</button>
        )}
      </div>
      {error && <p className="ti-form__hint ti-form__hint--problem" role="alert">{error}</p>}
    </div>
  );
}
