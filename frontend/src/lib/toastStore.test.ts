import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TOAST_CONFIG, showToast, useToastStore, visibleToastsOf } from './toastStore';

function queuedMessages(): string[] {
  return useToastStore.getState().queuedToasts.map((toast) => toast.message);
}

describe('toastStore', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    useToastStore.getState().dismissAllToasts();
  });

  afterEach(() => {
    useToastStore.getState().dismissAllToasts();
    vi.useRealTimers();
  });

  it('queues toasts oldest first and shows only the configured number at once', () => {
    const messages = Array.from({ length: TOAST_CONFIG.maximumVisibleToasts + 1 }, (_, index) => `Toast ${index}`);
    for (const message of messages) showToast({ message, kind: 'info' });
    expect(queuedMessages()).toEqual(messages);
    expect(visibleToastsOf(useToastStore.getState().queuedToasts).map((toast) => toast.message))
      .toEqual(messages.slice(0, TOAST_CONFIG.maximumVisibleToasts));
  });

  it('auto-dismisses info and success toasts after their configured time', () => {
    showToast({ message: 'Saved', kind: 'success' });
    vi.advanceTimersByTime(TOAST_CONFIG.autoDismissMillisecondsByKind.success - 1);
    expect(queuedMessages()).toEqual(['Saved']);
    vi.advanceTimersByTime(1);
    expect(queuedMessages()).toEqual([]);
  });

  it('starts a waiting toast timer only once it becomes visible', () => {
    const infoDuration = TOAST_CONFIG.autoDismissMillisecondsByKind.info;
    for (let index = 0; index < TOAST_CONFIG.maximumVisibleToasts; index++) showToast({ message: `Visible ${index}`, kind: 'info' });
    vi.advanceTimersByTime(infoDuration / 2);
    showToast({ message: 'Waiting', kind: 'info' });
    vi.advanceTimersByTime(infoDuration / 2);
    expect(queuedMessages()).toEqual(['Waiting']);
    vi.advanceTimersByTime(infoDuration - 1);
    expect(queuedMessages()).toEqual(['Waiting']);
    vi.advanceTimersByTime(1);
    expect(queuedMessages()).toEqual([]);
  });

  it('keeps errors until dismissed', () => {
    const toastId = showToast({ message: 'Sync failed', kind: 'error' });
    vi.advanceTimersByTime(TOAST_CONFIG.autoDismissMillisecondsByKind.error * 10);
    expect(queuedMessages()).toEqual(['Sync failed']);
    useToastStore.getState().dismissToast(toastId);
    expect(queuedMessages()).toEqual([]);
  });

  it('honours an explicit sticky flag either way', () => {
    showToast({ message: 'Pinned info', kind: 'info', sticky: true });
    showToast({ message: 'Passing error', kind: 'error', sticky: false });
    vi.advanceTimersByTime(TOAST_CONFIG.autoDismissMillisecondsByKind.error);
    expect(queuedMessages()).toEqual(['Pinned info']);
  });

  it('does not stack an identical toast that is already queued', () => {
    const first = showToast({ message: 'Sync failed', detail: 'timeout', kind: 'error' });
    const second = showToast({ message: 'Sync failed', detail: 'timeout', kind: 'error' });
    expect(second).toBe(first);
    expect(queuedMessages()).toEqual(['Sync failed']);
  });
});
