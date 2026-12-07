import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ForgetSyncStateButton } from './ForgetSyncStateButton';

const mocks = vi.hoisted(() => ({
  forgetSyncState: vi.fn(async () => ({ sync_state_deleted: true, saved_remote_root_forgotten: false })),
}));

vi.mock('../../lib/api', () => ({
  api: { forgetSyncState: mocks.forgetSyncState },
}));

describe('ForgetSyncStateButton', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('forgets the provider state only after the user confirms', async () => {
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(true);
    const onError = vi.fn();
    render(<ForgetSyncStateButton provider="dropbox" displayName="Dropbox" onError={onError} />);

    fireEvent.click(screen.getByRole('button', { name: 'Forget sync state' }));

    expect(confirm).toHaveBeenCalledTimes(1);
    expect(confirm.mock.calls[0]?.[0]).toContain('Forget the saved sync state for Dropbox?');
    await waitFor(() => expect(mocks.forgetSyncState).toHaveBeenCalledWith('dropbox'));
    expect(await screen.findByText('Sync state forgotten. The next sync starts fresh.')).toBeTruthy();
    expect(onError).not.toHaveBeenCalled();
  });

  it('says when the saved remote folder was forgotten with the state', async () => {
    vi.spyOn(window, 'confirm').mockReturnValue(true);
    mocks.forgetSyncState.mockResolvedValueOnce({ sync_state_deleted: true, saved_remote_root_forgotten: true });
    render(<ForgetSyncStateButton provider="dropbox" displayName="Dropbox" onError={vi.fn()} />);

    fireEvent.click(screen.getByRole('button', { name: 'Forget sync state' }));

    expect(await screen.findByText('Sync state and the saved remote folder forgotten. The next sync starts fresh.')).toBeTruthy();
  });

  it('does nothing when the user cancels the confirmation', () => {
    vi.spyOn(window, 'confirm').mockReturnValue(false);
    render(<ForgetSyncStateButton provider="dropbox" displayName="Dropbox" onError={vi.fn()} />);

    fireEvent.click(screen.getByRole('button', { name: 'Forget sync state' }));

    expect(mocks.forgetSyncState).not.toHaveBeenCalled();
  });

  it('explains the effect in the confirmation', () => {
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    render(<ForgetSyncStateButton provider="dropbox" displayName="Dropbox" onError={vi.fn()} />);

    fireEvent.click(screen.getByRole('button', { name: 'Forget sync state' }));

    const message = confirm.mock.calls[0]?.[0] ?? '';
    expect(message).toContain('The next sync starts fresh');
    expect(message).toContain('never deletes anything based on the old state');
    expect(message).toContain('The saved remote folder choice is forgotten too.');
  });
});
