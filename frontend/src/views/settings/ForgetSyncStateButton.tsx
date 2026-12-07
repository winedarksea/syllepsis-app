// "Forget sync state" for one cloud provider. The saved state is what lets a sync tell "deleted on
// the other side" from "never synced", so forgetting it makes the next sync compare everything afresh.
// It never deletes based on the old state, which is why the confirmation says so.

import { useState } from 'react';
import { api } from '../../lib/api';
import { requestConfirmation } from '../../lib/confirmDialogStore';
import type { ForgetSyncStateReport } from '../../types';

function forgetSyncStateConfirmMessage(displayName: string): string {
  return [
    `Forget the saved sync state for ${displayName}?`,
    '',
    'The next sync starts fresh: it compares every note with the remote copy and never deletes anything based on the old state.',
    'The saved remote folder choice is forgotten too.',
  ].join('\n');
}

function forgetSyncStateFeedback(report: ForgetSyncStateReport): string {
  if (report.sync_state_deleted && report.saved_remote_root_forgotten) {
    return 'Sync state and the saved remote folder forgotten. The next sync starts fresh.';
  }
  if (report.sync_state_deleted) return 'Sync state forgotten. The next sync starts fresh.';
  if (report.saved_remote_root_forgotten) return 'Saved remote folder forgotten. There was no saved sync state.';
  return 'No saved sync state to forget.';
}

export function ForgetSyncStateButton({ provider, displayName, onError, onForgotten }: {
  provider: string;
  displayName: string;
  onError: (error: unknown) => void;
  /** Called after the state was forgotten (which also clears a pending mass-deletion refusal). */
  onForgotten?: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<string | null>(null);

  const forget = async () => {
    const confirmed = await requestConfirmation({
      message: forgetSyncStateConfirmMessage(displayName),
      confirmLabel: 'Forget sync state',
      destructive: true,
    });
    if (!confirmed) return;
    setBusy(true);
    setFeedback(null);
    try {
      const report = await api.forgetSyncState(provider);
      setFeedback(forgetSyncStateFeedback(report));
      onForgotten?.();
    } catch (error) {
      onError(error);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="sv-forget-sync-state">
      <button className="sv-btn" disabled={busy} onClick={forget}>Forget sync state</button>
      {feedback && <p className="sv-connection-feedback success">{feedback}</p>}
    </div>
  );
}
