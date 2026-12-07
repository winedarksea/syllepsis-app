import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { MassDeletionDialog } from './MassDeletionDialog';
import { useStore } from '../lib/store';
import { useMassDeletionRefusalStore } from '../lib/massDeletionRefusalStore';
import type { MassDeletionRefusal } from '../types';

const mocks = vi.hoisted(() => ({
  listeners: {} as Record<string, (event: { payload: unknown }) => void>,
  syncToFolder: vi.fn(),
  syncManagedCloudNow: vi.fn(),
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (eventName: string, handler: (event: { payload: unknown }) => void) => {
    mocks.listeners[eventName] = handler;
    return () => { delete mocks.listeners[eventName]; };
  }),
}));

vi.mock('../lib/api', () => ({
  api: {
    syncToFolder: mocks.syncToFolder,
    syncManagedCloudNow: mocks.syncManagedCloudNow,
  },
}));

const OPEN_BOOK_PATH = '/books/field-notes';
const FOLDER_TARGET = { kind: 'folder', remotePath: '/remote/notes' } as const;
const CLOUD_TARGET = { kind: 'cloud', provider: 'dropbox' } as const;

function refusalWith(overrides: Partial<MassDeletionRefusal> = {}): MassDeletionRefusal {
  return {
    book_id: 'book-1',
    provider: 'dropbox',
    resolved_remote_root: '/Syllepsis/Field Notes',
    direction: 'remote',
    reason: 'opposite_side_empty',
    paths: ['a.md', 'b.md', 'c.md'],
    deletion_count: 3,
    syncable_file_count: 3,
    refusal_fingerprint: 'fp-1',
    ...overrides,
  };
}

function openRefusalFor(target: typeof FOLDER_TARGET | typeof CLOUD_TARGET, refusal = refusalWith()) {
  expect(useMassDeletionRefusalStore.getState().openRefusal(refusal, target, OPEN_BOOK_PATH)).toBe(true);
}

async function emitCloudSyncFinished(payload: unknown) {
  await act(async () => {
    mocks.listeners['cloud-sync-finished']({ payload });
  });
}

describe('MassDeletionDialog', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.listeners = {};
    useStore.setState({ book: { name: 'Field Notes', path: OPEN_BOOK_PATH, open_warning: null } });
    useMassDeletionRefusalStore.setState({ pending: null });
  });

  afterEach(() => {
    cleanup();
  });

  it('shows the book, destination, direction and reason, with the path list collapsed', () => {
    openRefusalFor(CLOUD_TARGET);
    render(<MassDeletionDialog />);

    expect(screen.getByRole('alertdialog', { name: 'Confirm deleting 3 files' })).toBeTruthy();
    expect(screen.getByText('Field Notes')).toBeTruthy();
    expect(screen.getByText('Dropbox at /Syllepsis/Field Notes')).toBeTruthy();
    expect(screen.getByText('Delete 3 files from Dropbox at /Syllepsis/Field Notes')).toBeTruthy();
    expect(screen.getByText(/The other side has no syncable files at all/)).toBeTruthy();
    expect(screen.getByText('a.md').closest('details')?.open).toBe(false);
  });

  it('says a local-direction refusal deletes from this device', () => {
    openRefusalFor(CLOUD_TARGET, refusalWith({ direction: 'local', deletion_count: 1, paths: ['only.md'] }));
    render(<MassDeletionDialog />);

    expect(screen.getByText('Delete 1 file from this device')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Delete 1 file (moved to sync trash)' })).toBeTruthy();
  });

  it('retries a folder pass against the same folder with the confirmed fingerprint', async () => {
    mocks.syncToFolder.mockResolvedValue({});
    openRefusalFor(FOLDER_TARGET);
    render(<MassDeletionDialog />);

    fireEvent.click(screen.getByRole('button', { name: 'Delete 3 files (moved to sync trash)' }));

    await waitFor(() => expect(useMassDeletionRefusalStore.getState().pending).toBeNull());
    expect(mocks.syncToFolder).toHaveBeenCalledWith('/remote/notes', {
      kind: 'propagate_confirmed_deletions',
      refusal_fingerprint: 'fp-1',
    });
    expect(mocks.syncManagedCloudNow).not.toHaveBeenCalled();
  });

  it('retries a cloud pass against the same provider, and keeps the files with keep_files', async () => {
    mocks.syncManagedCloudNow.mockResolvedValue(undefined);
    openRefusalFor(CLOUD_TARGET);
    render(<MassDeletionDialog />);

    fireEvent.click(screen.getByRole('button', { name: 'Keep 3 files' }));

    await waitFor(() => expect(useMassDeletionRefusalStore.getState().pending).toBeNull());
    expect(mocks.syncManagedCloudNow).toHaveBeenCalledWith('dropbox', { kind: 'keep_files' });
    expect(mocks.syncToFolder).not.toHaveBeenCalled();
  });

  it('routes a cloud-sync-finished refusal into the dialog and retries the cloud pass on Delete', async () => {
    mocks.syncManagedCloudNow.mockResolvedValue(undefined);
    render(<MassDeletionDialog />);
    await waitFor(() => expect(mocks.listeners['cloud-sync-finished']).toBeDefined());

    await emitCloudSyncFinished({ provider: 'dropbox', error: 'refused', mass_deletion_refusal: refusalWith() });
    fireEvent.click(screen.getByRole('button', { name: 'Delete 3 files (moved to sync trash)' }));

    await waitFor(() => expect(mocks.syncManagedCloudNow).toHaveBeenCalledWith('dropbox', {
      kind: 'propagate_confirmed_deletions',
      refusal_fingerprint: 'fp-1',
    }));
  });

  it('closes without retrying on Cancel and on Escape', () => {
    openRefusalFor(CLOUD_TARGET);
    const { unmount } = render(<MassDeletionDialog />);
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(useMassDeletionRefusalStore.getState().pending).toBeNull();
    expect(screen.queryByRole('alertdialog')).toBeNull();
    unmount();

    openRefusalFor(CLOUD_TARGET);
    render(<MassDeletionDialog />);
    fireEvent.keyDown(screen.getByRole('alertdialog'), { key: 'Escape' });
    expect(useMassDeletionRefusalStore.getState().pending).toBeNull();

    expect(mocks.syncManagedCloudNow).not.toHaveBeenCalled();
    expect(mocks.syncToFolder).not.toHaveBeenCalled();
  });

  it('discards the pending refusal when the book is switched, since the workspace unmounts', () => {
    openRefusalFor(FOLDER_TARGET);
    const { unmount } = render(<MassDeletionDialog />);

    unmount();

    expect(useMassDeletionRefusalStore.getState().pending).toBeNull();
  });

  it('re-prompts with the new refusal when a retry comes back for a changed deletion set', async () => {
    mocks.syncToFolder.mockRejectedValueOnce({
      kind: 'mass_deletion_refused',
      detail: refusalWith({ deletion_count: 5, paths: ['a.md', 'b.md', 'c.md', 'd.md', 'e.md'], refusal_fingerprint: 'fp-2' }),
    });
    mocks.syncToFolder.mockResolvedValueOnce({});
    openRefusalFor(FOLDER_TARGET);
    render(<MassDeletionDialog />);

    fireEvent.click(screen.getByRole('button', { name: 'Delete 3 files (moved to sync trash)' }));

    expect(await screen.findByRole('button', { name: 'Delete 5 files (moved to sync trash)' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Delete 5 files (moved to sync trash)' }));

    await waitFor(() => expect(useMassDeletionRefusalStore.getState().pending).toBeNull());
    expect(mocks.syncToFolder).toHaveBeenLastCalledWith('/remote/notes', {
      kind: 'propagate_confirmed_deletions',
      refusal_fingerprint: 'fp-2',
    });
  });

  it('updates to a changed deletion set reported by a background pass while it is open', async () => {
    openRefusalFor(CLOUD_TARGET);
    render(<MassDeletionDialog />);
    await waitFor(() => expect(mocks.listeners['cloud-sync-finished']).toBeDefined());

    await emitCloudSyncFinished({
      provider: 'dropbox',
      mass_deletion_refusal: refusalWith({ deletion_count: 2, refusal_fingerprint: 'fp-3' }),
    });

    expect(screen.getByRole('button', { name: 'Keep 2 files' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Keep 3 files' })).toBeNull();
  });

  it('shows a plain failure of the retry and keeps the prompt open', async () => {
    mocks.syncToFolder.mockRejectedValueOnce({ kind: 'message', detail: 'Remote folder is read-only' });
    openRefusalFor(FOLDER_TARGET);
    render(<MassDeletionDialog />);

    fireEvent.click(screen.getByRole('button', { name: 'Keep 3 files' }));
    expect(mocks.syncToFolder).toHaveBeenCalledWith('/remote/notes', { kind: 'keep_files' });

    expect(await screen.findByRole('alert')).toBeTruthy();
    expect(screen.getByText('Remote folder is read-only')).toBeTruthy();
    expect(useMassDeletionRefusalStore.getState().pending).not.toBeNull();
  });
});
