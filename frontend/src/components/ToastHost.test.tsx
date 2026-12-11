import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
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
});
