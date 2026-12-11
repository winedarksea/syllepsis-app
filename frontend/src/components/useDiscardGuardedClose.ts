// One cancel path for dialogs that hold input the user typed or picked: Escape, a backdrop click,
// the close button and Cancel all go through it. A clean dialog closes at once; a dirty one asks
// first (in-app, see confirmDialogStore) and stays open unless the user confirms the discard.

import { useCallback, useEffect, useRef } from 'react';
import { requestConfirmation } from '../lib/confirmDialogStore';

export const DISCARD_CONFIRM_LABEL = 'Discard';

export interface DiscardGuardedCloseOptions {
  /** True while closing would throw away input that exists only in this dialog. */
  hasUnsavedInput: boolean;
  /** Runs once the close is allowed: the dialog's own clean-up and unmount. */
  onClose: () => void;
  /** The question shown when dirty, e.g. "Discard the notes you picked to merge?". */
  discardMessage: string;
}

/** Returns the guarded close for Dialog's `onClose` and the dialog's own Cancel / close buttons. */
export function useDiscardGuardedClose({ hasUnsavedInput, onClose, discardMessage }: DiscardGuardedCloseOptions) {
  // Read at call time: the confirmation resolves after later renders, and Escape pressed twice
  // must not queue a second question behind the first.
  const latest = useRef({ hasUnsavedInput, onClose, discardMessage });
  useEffect(() => {
    latest.current = { hasUnsavedInput, onClose, discardMessage };
  });
  const confirmationPending = useRef(false);

  return useCallback(async () => {
    if (confirmationPending.current) return;
    if (!latest.current.hasUnsavedInput) {
      latest.current.onClose();
      return;
    }
    confirmationPending.current = true;
    try {
      const discard = await requestConfirmation({
        message: latest.current.discardMessage,
        confirmLabel: DISCARD_CONFIRM_LABEL,
        destructive: true,
      });
      if (discard) latest.current.onClose();
    } finally {
      confirmationPending.current = false;
    }
  }, []);
}
