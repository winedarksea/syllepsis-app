// The reconnect notice must hear a finished connect even with no notebook open: the launch
// screen's cloud wizard reconnects with no Workspace mounted.
import { act, cleanup, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from '../App';
import {
  CLOUD_SYNC_OAUTH_COMPLETED_EVENT, useCloudReconnectNoticeStore,
} from '../lib/cloudReconnectNotice';
import { useStore } from '../lib/store';

const eventHandlers = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn((name: string, handler: (event: { payload: unknown }) => void) => {
    eventHandlers.set(name, handler);
    return Promise.resolve(() => eventHandlers.delete(name));
  }),
}));
vi.mock('@tauri-apps/plugin-dialog', () => ({ ask: vi.fn() }));
vi.mock('../lib/updater', () => ({
  checkForUpdateOnStartup: vi.fn(() => Promise.resolve(null)),
  installUpdate: vi.fn(),
}));
vi.mock('../BookPicker', () => ({ BookPicker: () => <p>launch screen</p> }));
vi.mock('../Workspace', () => ({ Workspace: () => null }));

// jsdom has no matchMedia; App reads it for the system theme.
window.matchMedia = vi.fn().mockImplementation((query: string) => ({
  matches: false,
  media: query,
  addEventListener: vi.fn(),
  removeEventListener: vi.fn(),
})) as unknown as typeof window.matchMedia;

const driveNeedsReconnect = { provider: 'google_drive', display_name: 'Google Drive' };

describe('App reconnect notice wiring', () => {
  afterEach(() => {
    cleanup();
    eventHandlers.clear();
  });

  it('clears a provider notice when a connect finishes on the launch screen', async () => {
    useStore.getState().closeBook();
    useCloudReconnectNoticeStore.setState({
      visibleNotices: [driveNeedsReconnect],
      announcedProviders: new Set(['google_drive']),
    });
    render(<App />);
    await act(async () => {});

    act(() => eventHandlers.get(CLOUD_SYNC_OAUTH_COMPLETED_EVENT)?.({
      payload: { ...driveNeedsReconnect, connected: true, needs_reconnect: false },
    }));

    const { visibleNotices, announcedProviders } = useCloudReconnectNoticeStore.getState();
    expect(visibleNotices).toEqual([]);
    expect(announcedProviders.has('google_drive')).toBe(false);
  });
});
