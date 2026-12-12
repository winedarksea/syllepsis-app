import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { TOAST_CONFIG, showErrorToast, showToast, useToastStore } from '../lib/toastStore';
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

  it('keeps an action toast while focus is in it, names the action, and returns focus after it runs', () => {
    vi.useFakeTimers();
    try {
      const undo = vi.fn();
      render(<><button type="button">Where I was</button><ToastHost /></>);
      const whereIWas = screen.getByRole('button', { name: 'Where I was' });
      whereIWas.focus();
      act(() => {
        showToast({
          kind: 'info',
          message: 'Empty note discarded',
          action: { label: 'Undo', accessibleLabel: 'Undo: restore the discarded note', onAction: undo },
        });
      });
      // Reached by keyboard (Tab): the toast waits however long the writer takes.
      const undoButton = screen.getByRole('button', { name: 'Undo: restore the discarded note' });
      act(() => undoButton.focus());
      act(() => { vi.advanceTimersByTime(TOAST_CONFIG.autoDismissMillisecondsWithAction * 2); });
      expect(screen.getByText('Empty note discarded')).toBeTruthy();

      // jsdom does not turn Enter on a button into a click; the click is what Enter/Space trigger.
      fireEvent.click(undoButton);
      expect(undo).toHaveBeenCalledTimes(1);
      expect(screen.queryByText('Empty note discarded')).toBeNull();
      expect(document.activeElement).toBe(whereIWas);
    } finally {
      vi.useRealTimers();
    }
  });

  it('keeps a toast while the pointer is over it', () => {
    vi.useFakeTimers();
    try {
      render(<ToastHost />);
      act(() => { showToast({ kind: 'info', message: 'Hover me' }); });
      const card = screen.getByText('Hover me').closest('.toast')!;
      fireEvent.pointerEnter(card);
      act(() => { vi.advanceTimersByTime(TOAST_CONFIG.autoDismissMillisecondsByKind.info * 2); });
      expect(screen.getByText('Hover me')).toBeTruthy();
      fireEvent.pointerLeave(card);
      act(() => { vi.advanceTimersByTime(TOAST_CONFIG.autoDismissMillisecondsByKind.info); });
      expect(screen.queryByText('Hover me')).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });
});
