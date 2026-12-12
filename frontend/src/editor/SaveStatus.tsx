// Quiet save status beside the Save button. Its text changes only on state transitions, so the
// polite live region speaks once per transition (first edit after a save, save start, landed,
// failed), never per keystroke.

import { SAVE_STATUS_TEXT, type SaveStatusState } from './saveStatusState';
import './SaveStatus.css';

export function SaveStatus({
  state,
  failureMessage,
  failureDescriptionId,
  compact,
}: {
  state: SaveStatusState;
  /** The save error, shown as the tooltip while `state` is 'failed'. */
  failureMessage?: string | null;
  /** Id of the error banner that explains the failure. */
  failureDescriptionId?: string;
  compact: boolean;
}) {
  const failed = state === 'failed';
  return (
    <span
      className={`save-status save-status--${state}${compact ? ' save-status--compact' : ''}`}
      role="status"
      aria-live="polite"
      data-save-state={state}
      title={failed && failureMessage ? failureMessage : undefined}
      aria-describedby={failed && failureMessage ? failureDescriptionId : undefined}
    >
      {SAVE_STATUS_TEXT[state]}
    </span>
  );
}
