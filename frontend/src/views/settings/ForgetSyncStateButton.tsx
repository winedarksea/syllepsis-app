// "Forget sync state" for one cloud provider. The saved state is what lets a sync tell "deleted on
// the other side" from "never synced", so forgetting it makes the next sync compare everything afresh.
// It never deletes based on the old state, which is why the confirmation says so.

import { useState } from 'react';
import { api } from '../../lib/api';

function forgetSyncStateConfirmMessage(displayName: string): string {
  return [
    `Forget the saved sync state for ${displayName}?`,
    '',
    'The next sync starts fresh: it compares every note with the remote copy and never deletes anything based on the old state.',
    'The saved remote folder choice is forgotten too.',
  ].join('\n');
}

export function ForgetSyncStateButton({ provider, displayName, onError }: {
  provider: string;
  displayName: string;
  onError: (error: unknown) => void;
}) {
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<string | null>(null);

  const forget = async () => {
    if (!window.confirm(forgetSyncStateConfirmMessage(displayName))) return;
    setBusy(true);
    setFeedback(null);
    try {
      const report = await api.forgetSyncState(provider);
      setFeedback(report.sync_state_deleted
        ? 'Sync state forgotten. The next sync starts fresh.'
        : 'No saved sync state to forget.');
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
