import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { showErrorToast, showToast, useToastStore } from '../lib/toastStore';
import { ToastHost } from './ToastHost';

afterEach(() => {
  cleanup();
  useToastStore.getState().dismissAllToasts();
});

describe('ToastHost', () => {
  it('announces info politely and errors as alerts, with detail behind a disclosure', () => {
    render(<ToastHost />);
    act(() => {
      showToast({ kind: 'success', message: 'Synced (3 changes)' });
      showErrorToast('Publish failed\ncaused by: disk full', 'Publish failed');
    });
    expect(screen.getByRole('status').textContent).toContain('Synced (3 changes)');
    const alert = screen.getByRole('alert');
    expect(alert.textContent).toContain('Publish failed: Publish failed');
    expect(alert.querySelector('details pre')?.textContent).toBe('Publish failed\ncaused by: disk full');
  });

  it('removes a toast when its dismiss button is pressed', () => {
    render(<ToastHost />);
    act(() => { showToast({ kind: 'error', message: 'Sync error: offline' }); });
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss notification' }));
    expect(screen.queryByText('Sync error: offline')).toBeNull();
  });

  it('runs a toast action once and dismisses the toast; action toasts are never merged', () => {
    const firstUndo = vi.fn();
    const secondUndo = vi.fn();
    render(<ToastHost />);
    act(() => {
      showToast({ kind: 'info', message: 'Empty note discarded', action: { label: 'Undo', onAction: firstUndo } });
      showToast({ kind: 'info', message: 'Empty note discarded', action: { label: 'Undo', onAction: secondUndo } });
    });
    const undoButtons = screen.getAllByRole('button', { name: 'Undo' });
    expect(undoButtons).toHaveLength(2);
    fireEvent.click(undoButtons[1]);
    expect(secondUndo).toHaveBeenCalledTimes(1);
    expect(firstUndo).not.toHaveBeenCalled();
    expect(screen.getAllByRole('button', { name: 'Undo' })).toHaveLength(1);
  });
});
