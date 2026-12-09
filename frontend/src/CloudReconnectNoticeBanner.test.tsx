import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CloudReconnectNoticeBanner } from './CloudReconnectNoticeBanner';
import {
  CLOUD_SYNC_OAUTH_COMPLETED_EVENT, CLOUD_SYNC_RECONNECT_NEEDED_EVENT,
  useCloudReconnectNoticeListener, useCloudReconnectNoticeStore,
} from './lib/cloudReconnectNotice';
import { useStore } from './lib/store';
import { listen } from '@tauri-apps/api/event';

const eventHandlers = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn((name: string, handler: (event: { payload: unknown }) => void) => {
    eventHandlers.set(name, handler);
    return Promise.resolve(() => eventHandlers.delete(name));
  }),
}));

function emit(name: string, payload: unknown) {
  act(() => eventHandlers.get(name)?.({ payload }));
}

const driveNeedsReconnect = { provider: 'google_drive', display_name: 'Google Drive' };
const noticeText = /Google Drive needs reconnecting/;

function NoticeHost() {
  useCloudReconnectNoticeListener();
  return <CloudReconnectNoticeBanner />;
}

async function renderNoticeHost() {
  render(<NoticeHost />);
  // Let the listen() promises settle so the handlers are registered.
  await act(async () => {});
}

describe('CloudReconnectNoticeBanner', () => {
  beforeEach(() => {
    eventHandlers.clear();
    useCloudReconnectNoticeStore.setState({ visibleNotices: [], announcedProviders: new Set() });
    useStore.setState({ view: 'unsorted' });
  });
  afterEach(cleanup);

  it('appears on the reconnect-needed event and only once per provider', async () => {
    await renderNoticeHost();
    expect(screen.queryByText(noticeText)).toBeNull();

    emit(CLOUD_SYNC_RECONNECT_NEEDED_EVENT, driveNeedsReconnect);
    emit(CLOUD_SYNC_RECONNECT_NEEDED_EVENT, driveNeedsReconnect);
    expect(screen.getAllByText(noticeText)).toHaveLength(1);

    // Dismissed, the next failing background pass does not bring it back.
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    emit(CLOUD_SYNC_RECONNECT_NEEDED_EVENT, driveNeedsReconnect);
    expect(screen.queryByText(noticeText)).toBeNull();
  });

  it('re-arms after the provider reconnects', async () => {
    await renderNoticeHost();
    emit(CLOUD_SYNC_RECONNECT_NEEDED_EVENT, driveNeedsReconnect);
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));

    emit(CLOUD_SYNC_OAUTH_COMPLETED_EVENT, { provider: 'google_drive' });
    emit(CLOUD_SYNC_RECONNECT_NEEDED_EVENT, driveNeedsReconnect);

    expect(screen.getByText(noticeText)).toBeTruthy();
  });

  it('logs a listen that fails instead of swallowing it', async () => {
    const listenFailure = new Error('event bridge unavailable');
    vi.mocked(listen).mockImplementationOnce(() => Promise.reject(listenFailure));
    const consoleError = vi.spyOn(console, 'error').mockImplementation(() => {});

    await renderNoticeHost();

    expect(consoleError).toHaveBeenCalledWith(
      `Could not listen for ${CLOUD_SYNC_RECONNECT_NEEDED_EVENT}:`, listenFailure,
    );
    consoleError.mockRestore();
  });

  it('a disconnect clears the notice and re-arms it', async () => {
    await renderNoticeHost();
    emit(CLOUD_SYNC_RECONNECT_NEEDED_EVENT, driveNeedsReconnect);

    act(() => useCloudReconnectNoticeStore.getState().providerDisconnected('google_drive'));
    expect(screen.queryByText(noticeText)).toBeNull();

    emit(CLOUD_SYNC_RECONNECT_NEEDED_EVENT, driveNeedsReconnect);
    expect(screen.getByText(noticeText)).toBeTruthy();
  });

  it('opens Settings from the notice', async () => {
    await renderNoticeHost();
    emit(CLOUD_SYNC_RECONNECT_NEEDED_EVENT, driveNeedsReconnect);

    fireEvent.click(screen.getByRole('button', { name: 'Open Settings' }));

    expect(useStore.getState().view).toBe('settings');
    expect(screen.queryByText(noticeText)).toBeNull();
  });
});
