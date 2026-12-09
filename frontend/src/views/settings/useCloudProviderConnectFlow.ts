// Connect / disconnect flow shared by the Settings cloud panels: tracks which step a connect is at
// (so browser-only copy is shown only when a browser actually opened), the last disconnect outcome
// per provider, and the desktop OAuth completion events.

import { useCallback, useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { api } from '../../lib/api';
import { startCloudProviderConnect } from '../../lib/cloudConnect';
import { CLOUD_SYNC_OAUTH_COMPLETED_EVENT, useCloudReconnectNoticeStore } from '../../lib/cloudReconnectNotice';
import { useMassDeletionRefusalStore } from '../../lib/massDeletionRefusalStore';
import type { CloudSyncDisconnectResult, CloudSyncProviderStatus } from '../../types';

const CLOUD_SYNC_OAUTH_FAILED_EVENT = 'cloud-sync://oauth-failed';

/** `starting`: the connect call is running (on Android this is while the native consent sheet
 * is open). `awaiting_browser`: a browser tab was opened and the app waits for its callback. */
export type CloudConnectPhase = 'starting' | 'awaiting_browser';

export interface CloudProviderConnectFlowCallbacks {
  onConnected: (status: CloudSyncProviderStatus) => void;
  onDisconnected: (status: CloudSyncProviderStatus) => void;
  onError: (message: string) => void;
}

export interface CloudProviderConnectFlow {
  connectPhases: Readonly<Record<string, CloudConnectPhase>>;
  disconnectOutcomes: Readonly<Record<string, CloudSyncDisconnectResult>>;
  isConnectFlowBusy: (provider: string) => boolean;
  connect: (provider: string) => Promise<void>;
  disconnect: (provider: string) => Promise<void>;
}

/** Label for the panel's own connect button; null while the status row offers Reconnect. */
export function connectButtonLabel(status: CloudSyncProviderStatus | undefined): string | null {
  if (status?.needs_reconnect) return null;
  return status?.connected ? 'Reauthorize' : 'Connect';
}

function withoutProvider<T>(record: Record<string, T>, provider: string): Record<string, T> {
  if (!(provider in record)) return record;
  const next = { ...record };
  delete next[provider];
  return next;
}

export function useCloudProviderConnectFlow(callbacks: CloudProviderConnectFlowCallbacks): CloudProviderConnectFlow {
  const [connectPhases, setConnectPhases] = useState<Record<string, CloudConnectPhase>>({});
  const [disconnectOutcomes, setDisconnectOutcomes] = useState<Record<string, CloudSyncDisconnectResult>>({});
  const [disconnectingProvider, setDisconnectingProvider] = useState<string | null>(null);
  // Listeners are registered once; they read the latest callbacks through this ref.
  const callbacksRef = useRef(callbacks);
  callbacksRef.current = callbacks;

  const finishConnect = useCallback((status: CloudSyncProviderStatus) => {
    setConnectPhases((current) => withoutProvider(current, status.provider));
    callbacksRef.current.onConnected(status);
  }, []);

  useEffect(() => {
    const stopListeners: Array<() => void> = [];
    let disposed = false;
    // allSettled, not all: if one listen fails, the one that resolved must still be kept (and
    // stopped on unmount) rather than leaked.
    Promise.allSettled([
      listen<CloudSyncProviderStatus>(CLOUD_SYNC_OAUTH_COMPLETED_EVENT, (event) => finishConnect(event.payload)),
      // The failure payload names no provider; only one browser connect runs at a time.
      listen<string>(CLOUD_SYNC_OAUTH_FAILED_EVENT, (event) => {
        setConnectPhases({});
        callbacksRef.current.onError(event.payload);
      }),
    ]).then((results) => {
      for (const result of results) {
        if (result.status === 'rejected') {
          callbacksRef.current.onError(String(result.reason));
        } else if (disposed) {
          result.value();
        } else {
          stopListeners.push(result.value);
        }
      }
    });
    return () => {
      disposed = true;
      stopListeners.forEach((stop) => stop());
    };
  }, [finishConnect]);

  const connect = useCallback(async (provider: string) => {
    setConnectPhases((current) => ({ ...current, [provider]: 'starting' }));
    setDisconnectOutcomes((current) => withoutProvider(current, provider));
    try {
      const startKind = await startCloudProviderConnect(provider, finishConnect);
      if (startKind === 'browser_authorization') {
        // Only if still starting: the callback may already have landed.
        setConnectPhases((current) => (
          current[provider] === 'starting' ? { ...current, [provider]: 'awaiting_browser' } : current
        ));
      }
    } catch (error) {
      setConnectPhases((current) => withoutProvider(current, provider));
      callbacksRef.current.onError(String(error));
    }
  }, [finishConnect]);

  const disconnect = useCallback(async (provider: string) => {
    useMassDeletionRefusalStore.getState().discardPendingRefusal();
    setDisconnectingProvider(provider);
    setDisconnectOutcomes((current) => withoutProvider(current, provider));
    try {
      const outcome = await api.disconnectCloudSyncProvider(provider);
      useCloudReconnectNoticeStore.getState().providerDisconnected(provider);
      callbacksRef.current.onDisconnected(outcome.status);
      setDisconnectOutcomes((current) => ({ ...current, [provider]: outcome }));
    } catch (error) {
      callbacksRef.current.onError(String(error));
    } finally {
      setDisconnectingProvider(null);
    }
  }, []);

  const isConnectFlowBusy = useCallback(
    (provider: string) => provider in connectPhases || disconnectingProvider === provider,
    [connectPhases, disconnectingProvider],
  );

  return { connectPhases, disconnectOutcomes, isConnectFlowBusy, connect, disconnect };
}
