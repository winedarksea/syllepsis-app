import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MassDeletionRefusal } from '../../types';
import { useStore } from '../../lib/store';
import { useMassDeletionRefusalStore } from '../../lib/massDeletionRefusalStore';
import { PendingMassDeletionRefusalBanner } from './PendingMassDeletionRefusalBanner';
import { usePendingMassDeletionRefusals } from './usePendingMassDeletionRefusals';

const mocks = vi.hoisted(() => ({
  pendingMassDeletionRefusals: vi.fn(),
  cloudSyncFinishedListeners: [] as (() => void)[],
}));

vi.mock('../../lib/api', () => ({
  api: { pendingMassDeletionRefusals: mocks.pendingMassDeletionRefusals },
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (_event: string, handler: () => void) => {
    mocks.cloudSyncFinishedListeners.push(handler);
    return () => {};
  }),
}));

const OPEN_BOOK_PATH = '/books/field-notes';

function refusalWith(overrides: Partial<MassDeletionRefusal> = {}): MassDeletionRefusal {
  return {
    book_id: 'book-1',
    provider: 'dropbox',
    resolved_remote_root: '/Syllepsis/Field Notes',
    refused_directions: [{ direction: 'local', reason: 'exceeds_deletion_limit' }],
    local_deletion_paths: ['a.md', 'b.md'],
    remote_deletion_paths: ['c.md'],
    local_deletion_count: 2,
    remote_deletion_count: 1,
    local_syncable_file_count: 3,
    remote_syncable_file_count: 1,
    refusal_fingerprint: 'fp-1',
    ...overrides,
  };
}

function PanelUnderTest() {
  const { refusals } = usePendingMassDeletionRefusals(() => {});
  return <PendingMassDeletionRefusalBanner refusal={refusals.find((refusal) => refusal.provider === 'dropbox')} />;
}

describe('PendingMassDeletionRefusalBanner', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.cloudSyncFinishedListeners.length = 0;
    useStore.setState({ book: { name: 'Field Notes', path: OPEN_BOOK_PATH, book_id: 'book-1', open_warning: null } });
    useMassDeletionRefusalStore.setState({ pending: null });
  });

  afterEach(() => cleanup());

  it('shows a pending refusal after the dialog was cancelled and reopens it on Review', async () => {
    mocks.pendingMassDeletionRefusals.mockResolvedValue([refusalWith()]);
    render(<PanelUnderTest />);

    await screen.findByText('Sync paused: 3 deletions need confirmation.');
    fireEvent.click(screen.getByRole('button', { name: 'Review' }));

    const pending = useMassDeletionRefusalStore.getState().pending;
    expect(pending?.refusal.refusal_fingerprint).toBe('fp-1');
    expect(pending?.target).toEqual({ kind: 'cloud', provider: 'dropbox' });
  });

  it('clears once a finished pass leaves nothing pending', async () => {
    mocks.pendingMassDeletionRefusals.mockResolvedValueOnce([refusalWith()]);
    render(<PanelUnderTest />);
    await screen.findByRole('status');

    mocks.pendingMassDeletionRefusals.mockResolvedValue([]);
    await waitFor(() => expect(mocks.cloudSyncFinishedListeners.length).toBe(1));
    act(() => mocks.cloudSyncFinishedListeners[0]());

    await waitFor(() => expect(screen.queryByRole('status')).toBeNull());
  });

  it('renders nothing without a pending refusal', () => {
    const { container } = render(<PendingMassDeletionRefusalBanner refusal={undefined} />);
    expect(container.firstChild).toBeNull();
  });
});
