import { cleanup, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { CloudSyncProviderStatus, SyncConfig } from '../types';

const mocks = vi.hoisted(() => ({
  cloudSyncProviderDescriptors: vi.fn(),
  cloudSyncProviderStatuses: vi.fn(),
  pendingMassDeletionRefusals: vi.fn(),
}));

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), message: vi.fn() }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock('../lib/api', () => ({ api: mocks }));

import { SyncPanel } from './SettingsView';

const SYNC_CONFIG = {
  enabled: true,
  crdt_backend: 'loro',
  conflict_marker: 'conflict',
  external_edit_skew_secs: 2,
  author: '',
} as unknown as SyncConfig;

function driveStatus(overrides: Partial<CloudSyncProviderStatus>): CloudSyncProviderStatus {
  return {
    provider: 'google_drive',
    display_name: 'Google Drive',
    connected: true,
    needs_reconnect: false,
    requires_loro: true,
    active_for_current_book: false,
    ...overrides,
  };
}

async function renderPanelWith(status: CloudSyncProviderStatus) {
  mocks.cloudSyncProviderDescriptors.mockResolvedValue([
    { provider: 'google_drive', display_name: 'Google Drive', auth_url_base: 'https://example.invalid' },
  ]);
  mocks.cloudSyncProviderStatuses.mockResolvedValue([status]);
  mocks.pendingMassDeletionRefusals.mockResolvedValue([]);
  render(<SyncPanel value={SYNC_CONFIG} saveConfig={vi.fn()} onSaved={vi.fn()} onError={vi.fn()} />);
  // Rows render once the statuses load (the panel itself starts with no providers).
  await waitFor(() => expect(screen.getByRole('button', { name: 'Disconnect saved' })).toBeTruthy());
}

function syncNowButton(): HTMLButtonElement {
  return screen.getByRole('button', { name: 'Sync now' }) as HTMLButtonElement;
}

describe('SyncPanel cloud provider actions', () => {
  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('offers Use for this notebook and Sync now for a healthy connection', async () => {
    await renderPanelWith(driveStatus({}));
    expect(screen.getByRole('button', { name: 'Use for this notebook' })).toBeTruthy();
    cleanup();

    await renderPanelWith(driveStatus({ active_for_current_book: true }));
    expect(syncNowButton().disabled).toBe(false);
  });

  it('hides Use for this notebook while the provider needs reconnecting', async () => {
    await renderPanelWith(driveStatus({ needs_reconnect: true }));

    expect(screen.queryByRole('button', { name: 'Use for this notebook' })).toBeNull();
  });

  it('disables Sync now for the active provider while it needs reconnecting', async () => {
    await renderPanelWith(driveStatus({ needs_reconnect: true, active_for_current_book: true }));

    expect(syncNowButton().disabled).toBe(true);
  });
});
