// One cloud provider's connection state in Settings: Connected / Reconnect needed / Not connected,
// the step a running connect is at, and what the last disconnect did at the provider.

import type { CloudSyncDisconnectResult, CloudSyncProviderStatus } from '../../types';
import type { CloudConnectPhase } from './useCloudProviderConnectFlow';

interface CloudConnectionPill {
  label: string;
  className: string;
}

function connectionPill(
  status: CloudSyncProviderStatus | undefined,
  showActiveForCurrentBook: boolean,
): CloudConnectionPill {
  if (status?.needs_reconnect) return { label: 'Reconnect needed', className: 'warn' };
  if (showActiveForCurrentBook && status?.active_for_current_book) return { label: 'Active', className: 'ok' };
  // In the notebook panel a connection this book does not use is a warning, not success.
  if (status?.connected) return { label: 'Connected', className: showActiveForCurrentBook ? 'warn' : 'ok' };
  return { label: 'Not connected', className: '' };
}

function connectPhaseCopy(phase: CloudConnectPhase, displayName: string): string {
  return phase === 'awaiting_browser'
    ? `Finish signing in to ${displayName} in your browser.`
    : `Connecting to ${displayName}...`;
}

/** Revoke results: confirmed, failed (the message says where to remove access by hand), or a
 * local cleanup failure. Nothing at all when the device held no token to revoke. */
function DisconnectOutcome({ outcome }: { outcome: CloudSyncDisconnectResult }) {
  return (
    <>
      {outcome.revoked && <p className="sv-connection-feedback success">Access revoked.</p>}
      {outcome.revoke_error && <p className="sv-connection-feedback error" role="alert">{outcome.revoke_error}</p>}
      {outcome.cleanup_error && <p className="sv-connection-feedback error" role="alert">{outcome.cleanup_error}</p>}
    </>
  );
}

export interface CloudConnectionStatusProps {
  displayName: string;
  status: CloudSyncProviderStatus | undefined;
  connectPhase: CloudConnectPhase | undefined;
  disconnectOutcome: CloudSyncDisconnectResult | undefined;
  busy: boolean;
  onReconnect: () => void;
  /** The notebook panel distinguishes the provider this book syncs with ("Active"). */
  showActiveForCurrentBook?: boolean;
}

export function CloudConnectionStatus({
  displayName, status, connectPhase, disconnectOutcome, busy, onReconnect, showActiveForCurrentBook = false,
}: CloudConnectionStatusProps) {
  const pill = connectionPill(status, showActiveForCurrentBook);
  return (
    <>
      <div className="sv-provider-head">
        <span className="sv-provider-name">{displayName}</span>
        <span className={`sv-pill ${pill.className}`}>{pill.label}</span>
      </div>
      {status?.needs_reconnect && !connectPhase && (
        <div className="sv-connection-feedback warning">
          <span>{displayName} no longer accepts this device's sign-in, so sync is paused.</span>
          <button className="sv-btn" disabled={busy} onClick={onReconnect}>Reconnect</button>
        </div>
      )}
      {connectPhase && (
        <p className="sv-connection-feedback" role="status">{connectPhaseCopy(connectPhase, displayName)}</p>
      )}
      {disconnectOutcome && <DisconnectOutcome outcome={disconnectOutcome} />}
    </>
  );
}
