// Starts a cloud provider connect. Desktop returns an auth URL and finishes later through the
// `cloud-sync://oauth-completed` event; Google Drive on Android authorizes natively and returns
// the connected status straight away, so the caller applies it as that event would.

import { openUrl } from '@tauri-apps/plugin-opener';
import { api } from './api';
import type { CloudSyncProviderStatus } from '../types';

export async function startCloudProviderConnect(
  provider: string,
  onConnectedImmediately: (status: CloudSyncProviderStatus) => void,
): Promise<void> {
  const start = await api.connectCloudSyncProvider(provider);
  if (start.kind === 'completed') {
    onConnectedImmediately(start.status);
    return;
  }
  await openUrl(start.auth_url);
}
