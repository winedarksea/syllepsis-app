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
  pendingMassDeletionRefusals: vi.fn(),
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
    pendingMassDeletionRefusals: mocks.pendingMassDeletionRefusals,
  },
}));

const OPEN_BOOK_PATH = '/books/field-notes';
const OPEN_BOOK_ID = 'book-1';
const FOLDER_TARGET = { kind: 'folder', remotePath: '/remote/notes' } as const;
const CLOUD_TARGET = { kind: 'cloud', provider: 'dropbox' } as const;

function refusalWith(overrides: Partial<MassDeletionRefusal> = {}): MassDeletionRefusal {
  return {
    book_id: 'book-1',
    provider: 'dropbox',
    resolved_remote_root: '/Syllepsis/Field Notes',
    refused_directions: [{ direction: 'remote', reason: 'opposite_side_empty' }],
    local_deletion_paths: [],
    remote_deletion_paths: ['a.md', 'b.md', 'c.md'],
    local_deletion_count: 0,
    remote_deletion_count: 3,
    local_syncable_file_count: 0,
    remote_syncable_file_count: 3,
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
    mocks.pendingMassDeletionRefusals.mockResolvedValue([]);
    useStore.setState({ book: { name: 'Field Notes', path: OPEN_BOOK_PATH, book_id: OPEN_BOOK_ID, open_warning: null } });
    useMassDeletionRefusalStore.setState({ pending: null });
  });

  afterEach(() => {
    cleanup();
  });

  it('shows the book, destination, which side looked wrong and why, with the path list collapsed', () => {
    openRefusalFor(CLOUD_TARGET);
    render(<MassDeletionDialog />);

    expect(screen.getByRole('alertdialog', { name: 'Confirm deleting 3 files' })).toBeTruthy();
    expect(screen.getByText('Field Notes')).toBeTruthy();
    expect(screen.getByText('Dropbox at /Syllepsis/Field Notes')).toBeTruthy();
    expect(screen.getByText(/Deleting from Dropbox at \/Syllepsis\/Field Notes looks wrong: this device has no syncable files at all/)).toBeTruthy();
    expect(screen.getByText('3 files would be deleted from Dropbox at /Syllepsis/Field Notes')).toBeTruthy();
    expect(screen.queryByText(/would be deleted from this device/)).toBeNull();
    expect(screen.getByText('a.md').closest('details')?.open).toBe(false);
  });

  it('says a local-direction refusal deletes from this device', () => {
    openRefusalFor(CLOUD_TARGET, refusalWith({
      refused_directions: [{ direction: 'local', reason: 'exceeds_deletion_limit' }],
      local_deletion_paths: ['one.md', 'two.md'],
      local_deletion_count: 2,
      local_syncable_file_count: 3,
      remote_deletion_paths: [],
      remote_deletion_count: 0,
    }));
    render(<MassDeletionDialog />);

    expect(screen.getByText('2 files would be deleted from this device')).toBeTruthy();
    expect(screen.getByText(/Deleting from this device looks wrong: it would remove 2 of the 3 syncable files here/)).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Delete 2 files' })).toBeTruthy();
  });

  it('lists both sides, including a small deletion on the side that looked fine, and counts them together', () => {
    openRefusalFor(CLOUD_TARGET, refusalWith({
      refused_directions: [{ direction: 'local', reason: 'opposite_side_empty' }],
      local_deletion_paths: ['a.md', 'b.md', 'c.md', 'd.md'],
      local_deletion_count: 4,
      local_syncable_file_count: 4,
      remote_deletion_paths: ['small.md'],
      remote_deletion_count: 1,
    }));
    render(<MassDeletionDialog />);

    expect(screen.getByText('4 files would be deleted from this device')).toBeTruthy();
    expect(screen.getByText('1 file would be deleted from Dropbox at /Syllepsis/Field Notes')).toBeTruthy();
    expect(screen.getByText('small.md').closest('details')?.open).toBe(false);
    expect(screen.getAllByText(/looks wrong/)).toHaveLength(1);
    expect(screen.getByRole('button', { name: 'Keep 5 files' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Delete 5 files' })).toBeTruthy();
  });

  it('asks again, naming the smaller set, when the deletions changed since the last answer', () => {
    openRefusalFor(CLOUD_TARGET, refusalWith({
      refused_directions: [{ direction: 'local', reason: 'deletion_set_changed_since_answer' }],
      local_deletion_paths: ['left.md'],
      local_deletion_count: 1,
      local_syncable_file_count: 10,
      remote_deletion_paths: [],
      remote_deletion_count: 0,
    }));
    render(<MassDeletionDialog />);

    expect(screen.getByText(/changed since your last answer, so it asks again before removing 1 file/)).toBeTruthy();
    expect(screen.getByText(/sidecar\) is removed on both sides/)).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Keep 1 file' })).toBeTruthy();
  });

  it('explains each side when both looked wrong', () => {
    openRefusalFor(CLOUD_TARGET, refusalWith({
      refused_directions: [
        { direction: 'local', reason: 'exceeds_deletion_limit' },
        { direction: 'remote', reason: 'exceeds_deletion_limit' },
      ],
      local_deletion_paths: ['l1.md', 'l2.md'],
      local_deletion_count: 2,
      local_syncable_file_count: 3,
      remote_syncable_file_count: 3,
    }));
    render(<MassDeletionDialog />);

    expect(screen.getByText(/Deleting from this device looks wrong/)).toBeTruthy();
    expect(screen.getByText(/Deleting from Dropbox at \/Syllepsis\/Field Notes looks wrong: it would remove 3 of the 3/)).toBeTruthy();
  });

  it('retries a folder pass against the same folder with the confirmed fingerprint', async () => {
    mocks.syncToFolder.mockResolvedValue({});
    openRefusalFor(FOLDER_TARGET);
    render(<MassDeletionDialog />);

    fireEvent.click(screen.getByRole('button', { name: 'Delete 3 files' }));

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
    expect(mocks.syncManagedCloudNow).toHaveBeenCalledWith('dropbox', { kind: 'keep_files', refusal_fingerprint: 'fp-1' });
    expect(mocks.syncToFolder).not.toHaveBeenCalled();
  });

  it('routes a cloud-sync-finished refusal into the dialog and retries the cloud pass on Delete', async () => {
    mocks.syncManagedCloudNow.mockResolvedValue(undefined);
    render(<MassDeletionDialog />);
    await waitFor(() => expect(mocks.listeners['cloud-sync-finished']).toBeDefined());

    await emitCloudSyncFinished({ provider: 'dropbox', book_id: OPEN_BOOK_ID, error: 'refused', mass_deletion_refusal: refusalWith() });
    fireEvent.click(screen.getByRole('button', { name: 'Delete 3 files' }));

    await waitFor(() => expect(mocks.syncManagedCloudNow).toHaveBeenCalledWith('dropbox', {
      kind: 'propagate_confirmed_deletions',
      refusal_fingerprint: 'fp-1',
    }));
  });

  it('shows a refusal recorded while the book was opening, whose event fired before it mounted', async () => {
    mocks.pendingMassDeletionRefusals.mockResolvedValue([refusalWith()]);
    mocks.syncManagedCloudNow.mockResolvedValue(undefined);
    render(<MassDeletionDialog />);

    expect(await screen.findByRole('alertdialog', { name: 'Confirm deleting 3 files' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Delete 3 files' }));
    await waitFor(() => expect(mocks.syncManagedCloudNow).toHaveBeenCalledWith(
      'dropbox',
      { kind: 'propagate_confirmed_deletions', refusal_fingerprint: 'fp-1' },
    ));
  });

  it('keeps a newer refusal that reached the store before the pending refusals were read', async () => {
    mocks.pendingMassDeletionRefusals.mockResolvedValue([refusalWith({ refusal_fingerprint: 'fp-old' })]);
    openRefusalFor(CLOUD_TARGET, refusalWith({ refusal_fingerprint: 'fp-new' }));
    render(<MassDeletionDialog />);

    await waitFor(() => expect(mocks.pendingMassDeletionRefusals).toHaveBeenCalled());
    await act(async () => {});
    expect(useMassDeletionRefusalStore.getState().pending?.refusal.refusal_fingerprint).toBe('fp-new');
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
      detail: refusalWith({ remote_deletion_count: 5, remote_deletion_paths: ['a.md', 'b.md', 'c.md', 'd.md', 'e.md'], refusal_fingerprint: 'fp-2' }),
    });
    mocks.syncToFolder.mockResolvedValueOnce({});
    openRefusalFor(FOLDER_TARGET);
    render(<MassDeletionDialog />);

    fireEvent.click(screen.getByRole('button', { name: 'Delete 3 files' }));

    expect(await screen.findByRole('button', { name: 'Delete 5 files' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Delete 5 files' }));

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
      book_id: OPEN_BOOK_ID,
      mass_deletion_refusal: refusalWith({ remote_deletion_count: 2, remote_deletion_paths: ['a.md', 'b.md'], refusal_fingerprint: 'fp-3' }),
    });

    expect(screen.getByRole('button', { name: 'Keep 2 files' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Keep 3 files' })).toBeNull();
  });

  it('ignores a background refusal for a notebook that is no longer open', async () => {
    render(<MassDeletionDialog />);
    await waitFor(() => expect(mocks.listeners['cloud-sync-finished']).toBeDefined());

    await emitCloudSyncFinished({ provider: 'dropbox', book_id: 'closed-book', mass_deletion_refusal: refusalWith() });

    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(useMassDeletionRefusalStore.getState().pending).toBeNull();
  });

  it('shows a plain failure of the retry and keeps the prompt open', async () => {
    mocks.syncToFolder.mockRejectedValueOnce({ kind: 'message', detail: 'Remote folder is read-only' });
    openRefusalFor(FOLDER_TARGET);
    render(<MassDeletionDialog />);

    fireEvent.click(screen.getByRole('button', { name: 'Keep 3 files' }));
    expect(mocks.syncToFolder).toHaveBeenCalledWith('/remote/notes', { kind: 'keep_files', refusal_fingerprint: 'fp-1' });

    expect(await screen.findByRole('alert')).toBeTruthy();
    expect(screen.getByText('Remote folder is read-only')).toBeTruthy();
    expect(useMassDeletionRefusalStore.getState().pending).not.toBeNull();
  });
});
