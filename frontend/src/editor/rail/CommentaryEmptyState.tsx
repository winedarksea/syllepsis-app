// Commentary's empty state: says there is nothing yet and offers "Run fact-check", which queues
// the job straight away (no Run tool dialog) on the route the book configured for fact-checks.
// The editor's unsaved text is saved first, so the check reads what the writer sees; if that save
// fails nothing is queued and the text stays in the editor. Uses the shared EmptyState, so it reads
// like every other view's "nothing here yet" with one next step.

import { useState } from 'react';
import { EmptyState } from '../../components/EmptyState';
import { api } from '../../lib/api';
import { describeError } from '../../lib/describeError';
import { useStore } from '../../lib/store';
import { showToast } from '../../lib/toastStore';

export const FACT_CHECK_QUEUED_MESSAGE = 'Fact-check queued. Its result will appear here as commentary.';
export const COMMENTARY_EMPTY_TITLE = 'No commentary yet';
export const FACT_CHECK_BLOCKED_BY_UNSAVED_TEXT_MESSAGE =
  'Your unsaved changes could not be saved, so the fact-check was not queued. Your text is still in the editor.';

export interface CommentaryFactCheckProps {
  /** Saves the editor's text; resolves false when it could not be saved. */
  saveEditorTextFirst: () => Promise<boolean>;
  /** Set when AI tools cannot run on this note (a PIN-locked note); disables the button. */
  factCheckDisabledReason?: string;
}

interface Props extends CommentaryFactCheckProps {
  noteId: string;
}

export function CommentaryEmptyState({ noteId, saveEditorTextFirst, factCheckDisabledReason }: Props) {
  // Wakes the job tray's poller, which idles while no job is in flight.
  const notifyLlmJobSubmitted = useStore((state) => state.notifyLlmJobSubmitted);
  const [queueing, setQueueing] = useState(false);

  const queueFactCheck = async () => {
    setQueueing(true);
    try {
      if (!(await saveEditorTextFirst())) {
        showToast({ kind: 'error', message: FACT_CHECK_BLOCKED_BY_UNSAVED_TEXT_MESSAGE });
        return;
      }
      await api.enqueueLlmJob({ target_note_id: noteId, task: 'fact_check' });
      notifyLlmJobSubmitted();
      showToast({ kind: 'success', message: FACT_CHECK_QUEUED_MESSAGE });
    } catch (error) {
      const described = describeError(error);
      showToast({ kind: 'error', message: `Could not queue the fact-check: ${described.summary}`, detail: described.detail });
    } finally {
      setQueueing(false);
    }
  };

  return (
    <EmptyState
      className="commentary-empty"
      title={COMMENTARY_EMPTY_TITLE}
      description="Results from AI tools, and proposals on locked notes, appear here."
      action={{
        label: queueing ? 'Queueing…' : 'Run fact-check',
        onClick: () => void queueFactCheck(),
        busy: queueing,
        disabledReason: factCheckDisabledReason,
        // The rail is a side panel beside the writing: a quiet button, not the page's main action.
        primary: false,
      }}
    />
  );
}
