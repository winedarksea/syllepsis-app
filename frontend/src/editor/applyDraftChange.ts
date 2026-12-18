// Applies a previewed "Compare with draft" change to the draft and tells the writer what happened:
// a toast with Undo on success, a plain refusal when the draft changed under the captured place.

import { showToast } from '../lib/toastStore';
import type { DraftPassageTarget } from './draftPassageTarget';

export interface DraftChangeRequest {
  kind: 'insert' | 'replace';
  /** Exactly what the preview showed as added. */
  markdown: string;
}

export const DRAFT_CHANGED_NOTICE = 'Your draft changed where you were writing, so nothing was inserted or replaced. '
  + 'Put the caret back (or select the text again) and compare again.';
export const UNDO_AFTER_EDIT_NOTICE = 'The draft has changed since, so Undo here did nothing. Use Ctrl/Cmd+Z to step back.';

const APPLIED_MESSAGES: Record<DraftChangeRequest['kind'], string> = {
  insert: 'Passage inserted at the caret.',
  replace: 'Selection replaced with the passage.',
};

/** True when the draft changed. */
export function applyDraftChange(target: DraftPassageTarget, request: DraftChangeRequest): boolean {
  const outcome = request.kind === 'insert'
    ? target.insertMarkdown(request.markdown)
    : target.replaceSelection(request.markdown);
  if (!outcome.applied) {
    showToast({ kind: 'error', message: DRAFT_CHANGED_NOTICE });
    return false;
  }
  showToast({
    kind: 'success',
    message: APPLIED_MESSAGES[request.kind],
    action: {
      label: 'Undo',
      accessibleLabel: request.kind === 'insert' ? 'Undo: take the inserted passage out' : 'Undo: bring the replaced text back',
      onAction: () => {
        if (!outcome.undo()) showToast({ kind: 'info', message: UNDO_AFTER_EDIT_NOTICE });
      },
    },
  });
  return true;
}
