import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { answerConfirmDialog, renderConfirmDialogHost } from '../../components/confirmDialogTestHelpers';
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
    renderConfirmDialogHost();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('forgets the provider state only after the user confirms', async () => {
    const onError = vi.fn();
    render(<ForgetSyncStateButton provider="dropbox" displayName="Dropbox" onError={onError} />);

    fireEvent.click(screen.getByRole('button', { name: 'Forget sync state' }));

    expect(mocks.forgetSyncState).not.toHaveBeenCalled();
    expect(await answerConfirmDialog(true)).toContain('Forget the saved sync state for Dropbox?');
    await waitFor(() => expect(mocks.forgetSyncState).toHaveBeenCalledWith('dropbox'));
    expect(await screen.findByText('Sync state forgotten. The next sync starts fresh.')).toBeTruthy();
    expect(onError).not.toHaveBeenCalled();
  });

  it('says when the saved remote folder was forgotten with the state', async () => {
    mocks.forgetSyncState.mockResolvedValueOnce({ sync_state_deleted: true, saved_remote_root_forgotten: true });
    render(<ForgetSyncStateButton provider="dropbox" displayName="Dropbox" onError={vi.fn()} />);

    fireEvent.click(screen.getByRole('button', { name: 'Forget sync state' }));
    await answerConfirmDialog(true);

    expect(await screen.findByText('Sync state and the saved remote folder forgotten. The next sync starts fresh.')).toBeTruthy();
  });

  it('does nothing when the user cancels the confirmation', async () => {
    render(<ForgetSyncStateButton provider="dropbox" displayName="Dropbox" onError={vi.fn()} />);

    fireEvent.click(screen.getByRole('button', { name: 'Forget sync state' }));
    await answerConfirmDialog(false);

    expect(mocks.forgetSyncState).not.toHaveBeenCalled();
  });

  it('explains the effect in the confirmation', async () => {
    render(<ForgetSyncStateButton provider="dropbox" displayName="Dropbox" onError={vi.fn()} />);

    fireEvent.click(screen.getByRole('button', { name: 'Forget sync state' }));

    const message = await answerConfirmDialog(false);
    expect(message).toContain('The next sync starts fresh');
    expect(message).toContain('never deletes anything based on the old state');
    expect(message).toContain('The saved remote folder choice is forgotten too.');
  });
});
