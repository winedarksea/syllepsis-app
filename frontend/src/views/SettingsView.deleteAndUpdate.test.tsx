import { beforeEach, describe, expect, it, vi } from 'vitest';
import { announceDeletedBookThenClose, describeDeletedBookOutcome } from './settings/deletedBookOutcome';
import { checkForUpdateReportingFailure } from './settings/updateCheck';
import type { DeleteCurrentBookReport } from '../types';

const mocks = vi.hoisted(() => ({
  message: vi.fn<(text: string, options?: unknown) => Promise<void>>(async () => undefined),
  check: vi.fn<() => Promise<unknown>>(async () => null),
}));

vi.mock('@tauri-apps/plugin-dialog', () => ({ message: mocks.message }));
vi.mock('@tauri-apps/plugin-updater', () => ({ check: mocks.check }));

function report(cloud_cleanup: DeleteCurrentBookReport['cloud_cleanup']): DeleteCurrentBookReport {
  return { book_name: 'Field Notes', book_path: '/books/field-notes', cloud_cleanup };
}

const cleanupOutcome = { attempted: true, connected: true, deleted_object_count: 3, error: null };

describe('deleted notebook outcome', () => {
  beforeEach(() => vi.clearAllMocks());

  it('reports cloud-cleanup failures by provider', () => {
    const outcome = describeDeletedBookOutcome(report([
      { provider: 'dropbox', ...cleanupOutcome },
      { provider: 'gdrive', ...cleanupOutcome, error: 'token expired' },
    ]));
    expect(outcome).toEqual({
      cloudCleanupFailed: true,
      text: 'Deleted "Field Notes" locally. Cloud cleanup failed for 1 provider: gdrive: token expired',
    });
  });

  it('reports a clean delete with the number of cleaned providers', () => {
    expect(describeDeletedBookOutcome(report([{ provider: 'dropbox', ...cleanupOutcome }])).text)
      .toBe('Deleted "Field Notes". Cloud cleanup completed for 1 provider.');
    expect(describeDeletedBookOutcome(report([])).text).toBe('Deleted "Field Notes".');
  });

  it('closes the book only after the result dialog is dismissed', async () => {
    let dismissDialog: () => void = () => undefined;
    mocks.message.mockImplementationOnce(() => new Promise<void>((resolve) => { dismissDialog = resolve; }));
    const closeBook = vi.fn();

    const announced = announceDeletedBookThenClose(
      report([{ provider: 'gdrive', ...cleanupOutcome, error: 'offline' }]),
      closeBook,
    );
    await Promise.resolve();
    expect(mocks.message).toHaveBeenCalledWith(
      'Deleted "Field Notes" locally. Cloud cleanup failed for 1 provider: gdrive: offline',
      expect.objectContaining({ kind: 'error' }),
    );
    expect(closeBook).not.toHaveBeenCalled();

    dismissDialog();
    await announced;
    expect(closeBook).toHaveBeenCalledTimes(1);
  });

  it('still closes the deleted book when the dialog cannot be shown', async () => {
    const consoleError = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    mocks.message.mockRejectedValueOnce(new Error('dialog unavailable'));
    const closeBook = vi.fn();
    await announceDeletedBookThenClose(report([]), closeBook);
    expect(closeBook).toHaveBeenCalledTimes(1);
    expect(consoleError).toHaveBeenCalled();
    consoleError.mockRestore();
  });
});

describe('manual update check', () => {
  beforeEach(() => vi.clearAllMocks());

  it('surfaces a failed check instead of reporting up to date', async () => {
    mocks.check.mockRejectedValueOnce(new Error('network unreachable'));
    expect(await checkForUpdateReportingFailure()).toEqual({
      kind: 'failed',
      message: 'Update check failed: network unreachable',
    });
  });

  it('reports up to date only when the check succeeds with no update', async () => {
    mocks.check.mockResolvedValueOnce(null);
    expect(await checkForUpdateReportingFailure()).toEqual({ kind: 'up-to-date' });
    const update = { available: true, version: '9.9.9' };
    mocks.check.mockResolvedValueOnce(update);
    expect(await checkForUpdateReportingFailure()).toEqual({ kind: 'available', update });
  });
});
