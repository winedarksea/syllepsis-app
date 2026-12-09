// "Google Drive needs reconnecting": raised when a background sync pass finds the provider's grant
// gone. The backend repeats the event on every failing pass (one per auto-sync interval), so the
// notice is shown once per provider and stays quiet, even after a dismiss, until that provider
// connects again or is disconnected. Module-level so a book swap (which remounts the workspace)
// does not re-arm it.

import { useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import { create } from 'zustand';
import type { CloudSyncProviderStatus, CloudSyncReconnectNeeded } from '../types';

/** Mirrors syllepsis_tauri::commands::sync::CLOUD_SYNC_RECONNECT_NEEDED_EVENT. */
export const CLOUD_SYNC_RECONNECT_NEEDED_EVENT = 'cloud-sync-reconnect-needed';
/** Emitted by the desktop OAuth callback once a browser connect finishes. */
export const CLOUD_SYNC_OAUTH_COMPLETED_EVENT = 'cloud-sync://oauth-completed';

interface CloudReconnectNoticeState {
  /** Notices on screen, oldest first. */
  visibleNotices: CloudSyncReconnectNeeded[];
  /** Providers already announced since their last connect; further events for them are ignored. */
  announcedProviders: ReadonlySet<string>;
  reconnectNeeded: (notice: CloudSyncReconnectNeeded) => void;
  dismissReconnectNotice: (provider: string) => void;
  providerReconnected: (provider: string) => void;
  /** A disconnected provider has nothing to reconnect; a later connect starts afresh. */
  providerDisconnected: (provider: string) => void;
}

function withoutProviderNotice(state: CloudReconnectNoticeState, provider: string) {
  const announcedProviders = new Set(state.announcedProviders);
  announcedProviders.delete(provider);
  return {
    visibleNotices: state.visibleNotices.filter((notice) => notice.provider !== provider),
    announcedProviders,
  };
}

export const useCloudReconnectNoticeStore = create<CloudReconnectNoticeState>((set) => ({
  visibleNotices: [],
  announcedProviders: new Set(),
  reconnectNeeded: (notice) => set((state) => {
    if (state.announcedProviders.has(notice.provider)) return state;
    return {
      visibleNotices: [...state.visibleNotices, notice],
      announcedProviders: new Set(state.announcedProviders).add(notice.provider),
    };
  }),
  dismissReconnectNotice: (provider) => set((state) => ({
    visibleNotices: state.visibleNotices.filter((notice) => notice.provider !== provider),
  })),
  providerReconnected: (provider) => set((state) => withoutProviderNotice(state, provider)),
  providerDisconnected: (provider) => set((state) => withoutProviderNotice(state, provider)),
}));

function logListenFailure(eventName: string) {
  return (error: unknown) => console.error(`Could not listen for ${eventName}:`, error);
}

/** Feeds the notice store from backend events. Mount once at the app root, so a connect that
 * finishes while no notebook is open (the launch screen's cloud wizard) still clears the notice. */
export function useCloudReconnectNoticeListener() {
  useEffect(() => {
    const { reconnectNeeded, providerReconnected } = useCloudReconnectNoticeStore.getState();
    const stopListeners: Array<() => void> = [];
    let unmounted = false;
    const keep = (unlisten: () => void) => {
      if (unmounted) unlisten(); else stopListeners.push(unlisten);
    };
    listen<CloudSyncReconnectNeeded>(CLOUD_SYNC_RECONNECT_NEEDED_EVENT, (event) => reconnectNeeded(event.payload))
      .then(keep)
      .catch(logListenFailure(CLOUD_SYNC_RECONNECT_NEEDED_EVENT));
    // Browser connects finish through this event wherever they started (Settings, the cloud
    // wizard); native connects clear the notice in `startCloudProviderConnect`.
    listen<CloudSyncProviderStatus>(CLOUD_SYNC_OAUTH_COMPLETED_EVENT, (event) => providerReconnected(event.payload.provider))
      .then(keep)
      .catch(logListenFailure(CLOUD_SYNC_OAUTH_COMPLETED_EVENT));
    return () => {
      unmounted = true;
      stopListeners.forEach((stop) => stop());
    };
  }, []);
}
