import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { CloudSyncConnectStart, CloudSyncProviderStatus } from '../types';
import { startCloudProviderConnect } from './cloudConnect';

const mocks = vi.hoisted(() => ({
  connectCloudSyncProvider: vi.fn(),
  openUrl: vi.fn(async (_url: string) => {}),
}));

vi.mock('./api', () => ({
  api: { connectCloudSyncProvider: mocks.connectCloudSyncProvider },
}));

vi.mock('@tauri-apps/plugin-opener', () => ({
  openUrl: mocks.openUrl,
}));

const connectedDrive: CloudSyncProviderStatus = {
  provider: 'google_drive',
  display_name: 'Google Drive',
  connected: true,
  needs_reconnect: false,
  requires_loro: true,
  active_for_current_book: false,
};

describe('startCloudProviderConnect', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('opens the browser for a desktop OAuth start', async () => {
    const start: CloudSyncConnectStart = {
      kind: 'browser_authorization',
      provider: 'dropbox',
      auth_url: 'https://example.invalid/auth',
      redirect_uri: 'http://127.0.0.1/oauth-callback',
      state: 'csrf',
    };
    mocks.connectCloudSyncProvider.mockResolvedValue(start);
    const onConnectedImmediately = vi.fn();

    await startCloudProviderConnect('dropbox', onConnectedImmediately);

    expect(mocks.openUrl).toHaveBeenCalledWith('https://example.invalid/auth');
    expect(onConnectedImmediately).not.toHaveBeenCalled();
  });

  it('applies the status of a connect that completed natively, without a browser', async () => {
    mocks.connectCloudSyncProvider.mockResolvedValue({ kind: 'completed', status: connectedDrive });
    const onConnectedImmediately = vi.fn();

    await startCloudProviderConnect('google_drive', onConnectedImmediately);

    expect(onConnectedImmediately).toHaveBeenCalledWith(connectedDrive);
    expect(mocks.openUrl).not.toHaveBeenCalled();
  });
});
