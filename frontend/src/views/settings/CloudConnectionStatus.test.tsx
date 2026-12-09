import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CloudSyncDisconnectResult, CloudSyncProviderStatus } from '../../types';
import { deferred } from '../../editor/editorTestFixtures';
import { CloudConnectionStatus } from './CloudConnectionStatus';
import { connectButtonLabel, useCloudProviderConnectFlow } from './useCloudProviderConnectFlow';
import { listen } from '@tauri-apps/api/event';
import { useCloudReconnectNoticeStore } from '../../lib/cloudReconnectNotice';

const mocks = vi.hoisted(() => ({
  connectCloudSyncProvider: vi.fn(),
  disconnectCloudSyncProvider: vi.fn(),
  openUrl: vi.fn(async (_url: string) => {}),
}));

vi.mock('../../lib/api', () => ({
  api: {
    connectCloudSyncProvider: mocks.connectCloudSyncProvider,
    disconnectCloudSyncProvider: mocks.disconnectCloudSyncProvider,
  },
}));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: mocks.openUrl }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));

function driveStatus(overrides: Partial<CloudSyncProviderStatus> = {}): CloudSyncProviderStatus {
  return {
    provider: 'google_drive',
    display_name: 'Google Drive',
    connected: false,
    needs_reconnect: false,
    requires_loro: true,
    active_for_current_book: false,
    ...overrides,
  };
}

// The Settings row as the panels assemble it: status component, the panel's own connect button
// (hidden while the row offers Reconnect) and Disconnect.
function DriveRow({ initialStatus }: { initialStatus: CloudSyncProviderStatus }) {
  const [status, setStatus] = useState(initialStatus);
  const [errors, setErrors] = useState<string[]>([]);
  const flow = useCloudProviderConnectFlow({
    onConnected: setStatus,
    onDisconnected: setStatus,
    onError: (message) => setErrors((current) => [...current, message]),
  });
  const busy = flow.isConnectFlowBusy('google_drive');
  const connectLabel = connectButtonLabel(status);
  return (
    <div>
      <CloudConnectionStatus
        displayName="Google Drive"
        status={status}
        connectPhase={flow.connectPhases.google_drive}
        disconnectOutcome={flow.disconnectOutcomes.google_drive}
        busy={busy}
        onReconnect={() => flow.connect('google_drive')}
      />
      {connectLabel && <button disabled={busy} onClick={() => flow.connect('google_drive')}>{connectLabel}</button>}
      <button disabled={busy} onClick={() => flow.disconnect('google_drive')}>Disconnect saved</button>
      {errors.map((error) => <p key={error}>error: {error}</p>)}
    </div>
  );
}

function disconnectResult(overrides: Partial<CloudSyncDisconnectResult>): CloudSyncDisconnectResult {
  return { status: driveStatus(), revoked: false, revoke_error: null, cleanup_error: null, ...overrides };
}

describe('CloudConnectionStatus', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });
  afterEach(cleanup);

  it('offers one Reconnect button when the grant is lost, and clicking it starts the connect', async () => {
    mocks.connectCloudSyncProvider.mockReturnValue(new Promise(() => {}));
    render(<DriveRow initialStatus={driveStatus({ connected: true, needs_reconnect: true })} />);

    expect(screen.getByText('Reconnect needed')).toBeTruthy();
    expect(screen.queryByText('Connected')).toBeNull();
    const reconnectButtons = screen.getAllByRole('button', { name: 'Reconnect' });
    expect(reconnectButtons).toHaveLength(1);
    expect(screen.queryByRole('button', { name: 'Reauthorize' })).toBeNull();

    await act(async () => { fireEvent.click(reconnectButtons[0]); });

    expect(mocks.connectCloudSyncProvider).toHaveBeenCalledWith('google_drive');
    expect(screen.getByText('Connecting to Google Drive...')).toBeTruthy();
  });

  it('shows a native (completed) connect as in progress, then connected, with no browser copy', async () => {
    const nativeConsent = deferred<unknown>();
    mocks.connectCloudSyncProvider.mockReturnValue(nativeConsent.promise);
    render(<DriveRow initialStatus={driveStatus()} />);

    expect(screen.getByText('Not connected')).toBeTruthy();
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Connect' })); });
    expect(screen.getByText('Connecting to Google Drive...')).toBeTruthy();
    expect(screen.queryByText(/browser/i)).toBeNull();

    await act(async () => {
      nativeConsent.resolve({ kind: 'completed', status: driveStatus({ connected: true }) });
    });

    expect(screen.getByText('Connected')).toBeTruthy();
    expect(screen.queryByText(/Connecting to/)).toBeNull();
    expect(screen.queryByText(/browser/i)).toBeNull();
    expect(mocks.openUrl).not.toHaveBeenCalled();
  });

  it('keeps the finish-in-your-browser copy for a browser connect', async () => {
    mocks.connectCloudSyncProvider.mockResolvedValue({
      kind: 'browser_authorization',
      provider: 'google_drive',
      auth_url: 'https://example.invalid/auth',
      redirect_uri: 'http://127.0.0.1/oauth-callback',
      state: 'csrf',
    });
    render(<DriveRow initialStatus={driveStatus()} />);

    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Connect' })); });

    expect(mocks.openUrl).toHaveBeenCalledWith('https://example.invalid/auth');
    expect(screen.getByText('Finish signing in to Google Drive in your browser.')).toBeTruthy();
  });

  it('keeps the listener that registered when the other listen fails, and stops it on unmount', async () => {
    const stopCompletedListener = vi.fn();
    vi.mocked(listen)
      .mockImplementationOnce(() => Promise.resolve(stopCompletedListener))
      .mockImplementationOnce(() => Promise.reject(new Error('listen failed')));
    const { unmount } = render(<DriveRow initialStatus={driveStatus()} />);
    await act(async () => {});

    expect(screen.getByText('error: Error: listen failed')).toBeTruthy();
    expect(stopCompletedListener).not.toHaveBeenCalled();
    unmount();
    expect(stopCompletedListener).toHaveBeenCalledTimes(1);
  });

  describe('after Disconnect', () => {
    async function disconnectWith(result: CloudSyncDisconnectResult) {
      mocks.disconnectCloudSyncProvider.mockResolvedValue(result);
      render(<DriveRow initialStatus={driveStatus({ connected: true })} />);
      await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Disconnect saved' })); });
      expect(mocks.disconnectCloudSyncProvider).toHaveBeenCalledWith('google_drive');
      expect(screen.getByText('Not connected')).toBeTruthy();
    }

    it('clears the provider reconnect notice', async () => {
      useCloudReconnectNoticeStore.setState({
        visibleNotices: [{ provider: 'google_drive', display_name: 'Google Drive' }],
        announcedProviders: new Set(['google_drive']),
      });
      await disconnectWith(disconnectResult({ revoked: true }));
      const { visibleNotices, announcedProviders } = useCloudReconnectNoticeStore.getState();
      expect(visibleNotices).toEqual([]);
      expect(announcedProviders.has('google_drive')).toBe(false);
    });

    it('says access was revoked when the provider confirmed', async () => {
      await disconnectWith(disconnectResult({ revoked: true }));
      expect(screen.getByText('Access revoked.')).toBeTruthy();
    });

    it('shows the revoke error, which says where to remove access by hand', async () => {
      const revokeError = 'Could not revoke access. Remove it at myaccount.google.com/permissions.';
      await disconnectWith(disconnectResult({ revoke_error: revokeError }));
      expect(screen.getByText(revokeError)).toBeTruthy();
      expect(screen.queryByText('Access revoked.')).toBeNull();
    });

    it('shows a local cleanup error', async () => {
      const cleanupError = 'Tokens were deleted, but the connection record could not be updated.';
      await disconnectWith(disconnectResult({ revoked: true, cleanup_error: cleanupError }));
      expect(screen.getByText(cleanupError)).toBeTruthy();
      expect(screen.getByText('Access revoked.')).toBeTruthy();
    });

    it('says nothing when there was nothing on the device to revoke', async () => {
      await disconnectWith(disconnectResult({}));
      expect(screen.queryByText('Access revoked.')).toBeNull();
      expect(screen.queryByRole('alert')).toBeNull();
    });
  });
});
