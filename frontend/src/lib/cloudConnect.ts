// Starts a cloud provider connect. Desktop returns an auth URL and finishes later through the
// `cloud-sync://oauth-completed` event; Google Drive on Android authorizes natively and returns
// the connected status straight away, so the caller applies it as that event would.

import { openUrl } from '@tauri-apps/plugin-opener';
import { api } from './api';
import { useCloudReconnectNoticeStore } from './cloudReconnectNotice';
import type { CloudSyncConnectStart, CloudSyncProviderStatus } from '../types';

/** Which path the connect took, so callers show "finish in your browser" only for the browser. */
export type CloudConnectStartKind = CloudSyncConnectStart['kind'];

export async function startCloudProviderConnect(
  provider: string,
  onConnectedImmediately: (status: CloudSyncProviderStatus) => void,
): Promise<CloudConnectStartKind> {
  const start = await api.connectCloudSyncProvider(provider);
  if (start.kind === 'completed') {
    useCloudReconnectNoticeStore.getState().providerReconnected(start.status.provider);
    onConnectedImmediately(start.status);
    return start.kind;
  }
  await openUrl(start.auth_url);
  return start.kind;
}
