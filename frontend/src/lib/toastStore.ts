// Transient app-wide messages (sync results, failed actions) shown by the single <ToastHost /> in
// App. Replaces window.alert, which returns immediately in the Android WebView. Toasts queue: a few
// show at once, the rest wait, and each auto-dismiss timer starts only once its toast is on screen
// so a burst of messages is not dismissed before anyone could read it.

import { create } from 'zustand';
import { describeError } from './describeError';

export type ToastKind = 'info' | 'success' | 'error';

export interface ToastRequest {
  message: string;
  /** Raw text (e.g. the full backend error) shown behind a disclosure. */
  detail?: string;
  kind: ToastKind;
  /** Stay until dismissed. Defaults to true for errors so a failure is never missed. */
  sticky?: boolean;
  /** One button beside the message (e.g. Undo); pressing it also dismisses the toast. */
  action?: ToastAction;
}

export interface ToastAction {
  label: string;
  /** Spoken name with context ("Undo: restore the discarded note"); defaults to `label`. */
  accessibleLabel?: string;
  onAction: () => void;
}

/** Why a toast's auto-dismiss is on hold; it resumes once no reason is left. */
export type ToastPauseReason = 'pointer' | 'focus';

export interface Toast {
  toastId: number;
  message: string;
  detail?: string;
  kind: ToastKind;
  sticky: boolean;
  action?: ToastAction;
}

export const TOAST_CONFIG = {
  autoDismissMillisecondsByKind: { info: 4000, success: 4000, error: 8000 } satisfies Record<ToastKind, number>,
  /** A toast with an action (Undo) stays longer: reaching its button takes time. */
  autoDismissMillisecondsWithAction: 10000,
  stickyByDefaultByKind: { info: false, success: false, error: true } satisfies Record<ToastKind, boolean>,
  maximumVisibleToasts: 3,
} as const;

interface ToastState {
  /** Oldest first; the first `maximumVisibleToasts` are on screen. */
  queuedToasts: Toast[];
  showToast: (request: ToastRequest) => number;
  dismissToast: (toastId: number) => void;
  dismissAllToasts: () => void;
  /** Holds the auto-dismiss while the pointer is over the toast or focus is inside it. */
  pauseAutoDismiss: (toastId: number, reason: ToastPauseReason) => void;
  resumeAutoDismiss: (toastId: number, reason: ToastPauseReason) => void;
}

const autoDismissTimers = new Map<number, ReturnType<typeof setTimeout>>();
const pauseReasonsByToastId = new Map<number, Set<ToastPauseReason>>();

function clearAutoDismissTimer(toastId: number) {
  const timer = autoDismissTimers.get(toastId);
  if (timer) clearTimeout(timer);
  autoDismissTimers.delete(toastId);
}

function autoDismissMillisecondsFor(toast: Toast): number {
  return toast.action
    ? TOAST_CONFIG.autoDismissMillisecondsWithAction
    : TOAST_CONFIG.autoDismissMillisecondsByKind[toast.kind];
}
let nextToastId = 1;

export function visibleToastsOf(queuedToasts: Toast[]): Toast[] {
  return queuedToasts.slice(0, TOAST_CONFIG.maximumVisibleToasts);
}

export const useToastStore = create<ToastState>((set, get) => {
  function startTimersForVisibleToasts() {
    for (const toast of visibleToastsOf(get().queuedToasts)) {
      if (toast.sticky || autoDismissTimers.has(toast.toastId) || pauseReasonsByToastId.has(toast.toastId)) continue;
      const timer = setTimeout(() => get().dismissToast(toast.toastId), autoDismissMillisecondsFor(toast));
      autoDismissTimers.set(toast.toastId, timer);
    }
  }

  return {
    queuedToasts: [],
    showToast: (request) => {
      // A repeated failure (e.g. every sync pass erroring the same way) should not stack copies.
      // Toasts with an action are never merged: each action belongs to its own event.
      const duplicate = !request.action && get().queuedToasts.find((toast) => !toast.action &&
        toast.kind === request.kind && toast.message === request.message && toast.detail === request.detail);
      if (duplicate) return duplicate.toastId;
      const toast: Toast = {
        toastId: nextToastId++,
        message: request.message,
        detail: request.detail,
        kind: request.kind,
        sticky: request.sticky ?? TOAST_CONFIG.stickyByDefaultByKind[request.kind],
        action: request.action,
      };
      set((state) => ({ queuedToasts: [...state.queuedToasts, toast] }));
      startTimersForVisibleToasts();
      return toast.toastId;
    },
    dismissToast: (toastId) => {
      clearAutoDismissTimer(toastId);
      pauseReasonsByToastId.delete(toastId);
      set((state) => ({ queuedToasts: state.queuedToasts.filter((toast) => toast.toastId !== toastId) }));
      startTimersForVisibleToasts();
    },
    dismissAllToasts: () => {
      for (const timer of autoDismissTimers.values()) clearTimeout(timer);
      autoDismissTimers.clear();
      pauseReasonsByToastId.clear();
      set({ queuedToasts: [] });
    },
    pauseAutoDismiss: (toastId, reason) => {
      if (!get().queuedToasts.some((toast) => toast.toastId === toastId)) return;
      const reasons = pauseReasonsByToastId.get(toastId) ?? new Set<ToastPauseReason>();
      reasons.add(reason);
      pauseReasonsByToastId.set(toastId, reasons);
      clearAutoDismissTimer(toastId);
    },
    // The full time starts again: the writer may have been reading it.
    resumeAutoDismiss: (toastId, reason) => {
      const reasons = pauseReasonsByToastId.get(toastId);
      if (!reasons?.delete(reason) || reasons.size > 0) return;
      pauseReasonsByToastId.delete(toastId);
      startTimersForVisibleToasts();
    },
  };
});

/** Callable from anywhere (event handlers, async catch blocks); returns the toast's id. */
export function showToast(request: ToastRequest): number {
  return useToastStore.getState().showToast(request);
}

/** Error toast from a caught value: `context` names what failed ("Publish failed"), the summary
 * says why, and the raw error goes behind the disclosure. */
export function showErrorToast(error: unknown, context?: string): number {
  const { summary, detail } = describeError(error);
  return showToast({ kind: 'error', message: context ? `${context}: ${summary}` : summary, detail });
}

export function dismissToast(toastId: number) {
  useToastStore.getState().dismissToast(toastId);
}
