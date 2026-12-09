import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ExportLogsButton } from './ExportLogsButton';

const mocks = vi.hoisted(() => ({
  exportLogs: vi.fn(async (_path: string) => 3),
  saveDialog: vi.fn(async (_options: unknown): Promise<string | null> => '/tmp/logs.zip'),
}));

vi.mock('../../lib/api', () => ({
  api: { exportLogs: mocks.exportLogs },
}));

vi.mock('@tauri-apps/plugin-dialog', () => ({
  save: mocks.saveDialog,
}));

describe('ExportLogsButton', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    cleanup();
  });

  it('exports the logs to the chosen destination and reports the file count', async () => {
    const onError = vi.fn();
    render(<ExportLogsButton onError={onError} />);

    fireEvent.click(screen.getByRole('button', { name: 'Export logs' }));

    await waitFor(() => expect(mocks.exportLogs).toHaveBeenCalledWith('/tmp/logs.zip'));
    expect(await screen.findByText('Exported 3 log files.')).toBeTruthy();
    expect(onError).not.toHaveBeenCalled();
  });

  it('does nothing when the save dialog is cancelled', async () => {
    mocks.saveDialog.mockResolvedValueOnce(null);
    render(<ExportLogsButton onError={vi.fn()} />);

    fireEvent.click(screen.getByRole('button', { name: 'Export logs' }));

    await waitFor(() => expect(mocks.saveDialog).toHaveBeenCalled());
    expect(mocks.exportLogs).not.toHaveBeenCalled();
  });

  it('reports a failing save dialog through onError and re-enables the button', async () => {
    mocks.saveDialog.mockRejectedValueOnce('dialog unavailable');
    const onError = vi.fn();
    render(<ExportLogsButton onError={onError} />);

    fireEvent.click(screen.getByRole('button', { name: 'Export logs' }));

    await waitFor(() => expect(onError).toHaveBeenCalledWith('dialog unavailable'));
    expect(mocks.exportLogs).not.toHaveBeenCalled();
    await waitFor(() => expect((screen.getByRole('button', { name: 'Export logs' }) as HTMLButtonElement).disabled).toBe(false));
  });

  it('reports a failed export through onError', async () => {
    mocks.exportLogs.mockRejectedValueOnce('No log files have been written yet.');
    const onError = vi.fn();
    render(<ExportLogsButton onError={onError} />);

    fireEvent.click(screen.getByRole('button', { name: 'Export logs' }));

    await waitFor(() => expect(onError).toHaveBeenCalledWith('No log files have been written yet.'));
  });
});
