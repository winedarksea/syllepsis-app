// Which save status the editor shows, from its save flags.

export type SaveStatusState = 'saved' | 'saving' | 'unsaved' | 'failed';

export const SAVE_STATUS_TEXT: Record<SaveStatusState, string> = {
  saved: 'Saved',
  saving: 'Saving…',
  unsaved: 'Unsaved changes',
  failed: 'Not saved',
};

/** A failure outranks pending edits: the text typed since is still unsaved, and the user needs
 * to know the last attempt did not land. */
export function resolveSaveStatusState(flags: { saving: boolean; saveFailed: boolean; dirty: boolean }): SaveStatusState {
  if (flags.saving) return 'saving';
  if (flags.saveFailed) return 'failed';
  return flags.dirty ? 'unsaved' : 'saved';
}
