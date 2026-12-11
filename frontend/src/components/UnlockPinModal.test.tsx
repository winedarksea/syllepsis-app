// An unlock that finishes an interrupted PIN change may restore unreadable notes from an older
// copy; the modal closes on success, so the report must reach the workspace banner.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { UnlockPinModal } from './UnlockPinModal';
import { usePinLockStore } from '../lib/pinLock';
import { useStore } from '../lib/store';
import { useWorkspaceNoticeStore } from '../workspaceNoticeStore';
import type { BookInfo, PinLockStatus } from '../types';

const mocks = vi.hoisted(() => ({
  unlockBook: vi.fn<(pin: string, remember: boolean) => Promise<PinLockStatus>>(),
}));

vi.mock('../lib/api', () => ({
  api: {
    unlockBook: mocks.unlockBook,
    getPinLockStatus: vi.fn(async () => null),
  },
}));
vi.mock('../lib/biometric', () => ({ passBiometricGateIfAvailable: vi.fn(async () => false) }));

function unlockedStatus(notesRecoveredFromStaleBase: string[]): PinLockStatus {
  return {
    configured: true,
    hint: null,
    unlocked: true,
    idle_relock_minutes: 5,
    remembered_key_available: false,
    notes_recovered_from_stale_base: notesRecoveredFromStaleBase,
  };
}

async function submitPin() {
  render(<UnlockPinModal />);
  fireEvent.change(screen.getByPlaceholderText('PIN'), { target: { value: '1234' } });
  fireEvent.click(screen.getByRole('button', { name: 'Unlock' }));
  await waitFor(() => expect(usePinLockStore.getState().modalOpen).toBe(false));
}

beforeEach(() => {
  cleanup();
  vi.clearAllMocks();
  useStore.setState({ book: { path: '/books/open' } as BookInfo });
  useWorkspaceNoticeStore.setState({ notice: null });
  usePinLockStore.setState({ modalOpen: true, status: null });
});

describe('UnlockPinModal stale-copy recovery report', () => {
  it('raises a workspace notice naming how many notes were restored from an older copy', async () => {
    mocks.unlockBook.mockResolvedValue(unlockedStatus(['note-a', 'note-b']));

    await submitPin();

    const notice = useWorkspaceNoticeStore.getState().notice;
    expect(notice?.bookPath).toBe('/books/open');
    expect(notice?.message).toMatch(/2 locked notes could not be read/);
  });

  it('raises no notice for an ordinary unlock', async () => {
    mocks.unlockBook.mockResolvedValue(unlockedStatus([]));

    await submitPin();

    expect(useWorkspaceNoticeStore.getState().notice).toBeNull();
  });
});

describe('UnlockPinModal dismissal', () => {
  it('cancels on Escape but never on a click beside the prompt', () => {
    render(<UnlockPinModal />);
    const dialog = screen.getByRole('dialog', { name: 'Enter PIN' });

    fireEvent.click(dialog.parentElement!);
    expect(usePinLockStore.getState().modalOpen).toBe(true);

    fireEvent.keyDown(dialog, { key: 'Escape' });
    expect(usePinLockStore.getState().modalOpen).toBe(false);
  });

  it('stays up on Escape while an unlock is running', async () => {
    mocks.unlockBook.mockReturnValue(new Promise(() => {}));
    render(<UnlockPinModal />);
    fireEvent.change(screen.getByPlaceholderText('PIN'), { target: { value: '1234' } });
    fireEvent.click(screen.getByRole('button', { name: 'Unlock' }));
    await waitFor(() => expect((screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement).disabled).toBe(true));

    fireEvent.keyDown(screen.getByRole('dialog', { name: 'Enter PIN' }), { key: 'Escape' });
    expect(usePinLockStore.getState().modalOpen).toBe(true);
  });
});
