// The one on-screen host for lib/toastStore. Mounted once in App, outside the book-keyed Workspace,
// so the BookPicker can toast too. Portaled into document.body so it inherits the theme there
// (lib/useThemeOnDocumentBody) and is not clipped by any scrolling view.
// Two live regions: errors interrupt (role="alert"), everything else waits politely. Both stay
// mounted while empty because screen readers only announce changes to regions that already exist.

import { useEffect, useRef, type FocusEvent } from 'react';
import { createPortal } from 'react-dom';
import { usePinLockStore } from '../lib/pinLock';
import { useToastStore, visibleToastsOf, type Toast } from '../lib/toastStore';
import { Icon } from './Icon';
import './DescribedErrorMessage.css';
import './ToastHost.css';

const ICON_BY_KIND: Record<Toast['kind'], string> = {
  info: 'info',
  success: 'check_circle',
  error: 'error',
};

export function ToastHost() {
  const queuedToasts = useToastStore((state) => state.queuedToasts);
  const pinUnlockPromptOpen = usePinLockStore((state) => state.modalOpen);
  // Toasts can carry note titles and paths, and the unlock prompt's backdrop is translucent:
  // clear them when it opens and show none while it is up.
  useEffect(() => {
    if (pinUnlockPromptOpen) useToastStore.getState().dismissAllToasts();
  }, [pinUnlockPromptOpen]);
  const visibleToasts = pinUnlockPromptOpen ? [] : visibleToastsOf(queuedToasts);
  const errorToasts = visibleToasts.filter((toast) => toast.kind === 'error');
  const otherToasts = visibleToasts.filter((toast) => toast.kind !== 'error');

  return createPortal(
    <div className="toast-host">
      <div className="toast-region" role="alert">
        {errorToasts.map((toast) => <ToastCard key={toast.toastId} toast={toast} />)}
      </div>
      <div className="toast-region" role="status" aria-live="polite">
        {otherToasts.map((toast) => <ToastCard key={toast.toastId} toast={toast} />)}
      </div>
    </div>,
    document.body,
  );
}

function ToastCard({ toast }: { toast: Toast }) {
  const { dismissToast, pauseAutoDismiss, resumeAutoDismiss } = useToastStore.getState();
  const dismiss = () => dismissToast(toast.toastId);
  // Where focus was before it entered this toast: the action's toast disappears on use, and focus
  // goes back there instead of falling to <body>.
  const focusBeforeToastRef = useRef<HTMLElement | null>(null);
  const focusEnteredFrom = (event: FocusEvent<HTMLDivElement>) => {
    const from = event.relatedTarget;
    if (from instanceof HTMLElement && !event.currentTarget.contains(from)) focusBeforeToastRef.current = from;
    pauseAutoDismiss(toast.toastId, 'focus');
  };
  const focusLeft = (event: FocusEvent<HTMLDivElement>) => {
    const to = event.relatedTarget;
    if (to instanceof Node && event.currentTarget.contains(to)) return;
    resumeAutoDismiss(toast.toastId, 'focus');
  };
  const runAction = () => {
    const focusBeforeToast = focusBeforeToastRef.current;
    dismiss();
    toast.action?.onAction();
    if (focusBeforeToast?.isConnected) focusBeforeToast.focus();
  };
  return (
    <div
      className={`toast toast--${toast.kind}`}
      data-toast-id={toast.toastId}
      onPointerEnter={() => pauseAutoDismiss(toast.toastId, 'pointer')}
      onPointerLeave={() => resumeAutoDismiss(toast.toastId, 'pointer')}
      onFocus={focusEnteredFrom}
      onBlur={focusLeft}
    >
      <Icon name={ICON_BY_KIND[toast.kind]} size={18} className="toast-icon" />
      <div className="toast-content">
        <p className="toast-message">{toast.message}</p>
        {toast.detail && (
          <details className="described-error-detail">
            <summary>Details</summary>
            <pre>{toast.detail}</pre>
          </details>
        )}
      </div>
      {toast.action && (
        <button
          type="button"
          className="btn btn--ghost btn--sm toast-action"
          aria-label={toast.action.accessibleLabel}
          onClick={runAction}
        >
          {toast.action.label}
        </button>
      )}
      <button type="button" className="toast-dismiss" onClick={dismiss} aria-label="Dismiss notification" title="Dismiss">
        <Icon name="close" size={16} />
      </button>
    </div>
  );
}
