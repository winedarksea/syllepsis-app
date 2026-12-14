// Shared modal shell: portal into document.body (so the theme applied there reaches it), one
// backdrop, title / body / actions slots, and useModalDialog's inert background and focus trap.
// Content-specific dialogs (ConfirmDialog, editor dialogs) supply the slots and their own logic.

import {
  useCallback, useEffect, useId, useRef,
  type FormEvent, type KeyboardEvent as ReactKeyboardEvent, type MouseEvent, type ReactNode, type RefObject,
} from 'react';
import { createPortal } from 'react-dom';
import { useModalDialog } from './useModalDialog';
import { useBackLayer } from '../lib/backLayers';
import { useDialogViewportFit } from './useDialogViewportFit';
import './Dialog.css';

export type DialogSize = 'sm' | 'md' | 'lg';

export interface DialogProps {
  open: boolean;
  /** Cancel path: Escape, a backdrop click (see closeOnBackdropClick) and any Close button. */
  onClose: () => void;
  /** Rendered as the dialog's heading and used as its accessible name. */
  title?: ReactNode;
  children?: ReactNode;
  /** Buttons row at the bottom; stays visible while the body scrolls. */
  actions?: ReactNode;
  /** False while the dialog must stay up (a running LLM job): Escape, backdrop clicks and Android
   * Back do nothing (Back is still consumed, so it cannot reach the view or leave the app). */
  dismissible?: boolean;
  /** Defaults to `dismissible`. Turn off where a stray tap outside would lose typed text. */
  closeOnBackdropClick?: boolean;
  role?: 'dialog' | 'alertdialog';
  /** Accessible name when there is no `title`. */
  ariaLabel?: string;
  /** Overrides the title as the accessible name (e.g. a message element inside the body). */
  ariaLabelledBy?: string;
  ariaDescribedBy?: string;
  size?: DialogSize;
  /** Panel element id, for a trigger's aria-controls. */
  id?: string;
  /** Extra classes on the panel / backdrop (e.g. a feature's own z-index or accent). */
  className?: string;
  backdropClassName?: string;
  /** Render the panel as a <form> so Enter submits; `onSubmit` receives the event. */
  onSubmit?: (event: FormEvent<HTMLFormElement>) => void;
  /** Focused on open instead of the panel itself. */
  initialFocusRef?: RefObject<HTMLElement | null>;
  /** Focus the heading on open (a decision to read first, no field to type in); ignored with
   * `initialFocusRef`. */
  focusTitleOnOpen?: boolean;
  /** On phone widths, dock to the bottom edge as a full-width sheet (thumb reach, gesture bar). */
  sheet?: boolean;
}

export function Dialog(props: DialogProps) {
  if (!props.open) return null;
  // Separate component so useModalDialog's set-up/tear-down tracks open/close as mount/unmount.
  return <OpenDialog {...props} />;
}

function OpenDialog({
  onClose,
  title,
  children,
  actions,
  dismissible = true,
  closeOnBackdropClick,
  role = 'dialog',
  ariaLabel,
  ariaLabelledBy,
  ariaDescribedBy,
  size = 'md',
  id,
  className,
  backdropClassName,
  onSubmit,
  initialFocusRef,
  focusTitleOnOpen = false,
  sheet = false,
}: DialogProps) {
  const panelRef = useRef<HTMLElement>(null);
  const titleRef = useRef<HTMLHeadingElement>(null);
  const titleId = useId();
  // Read through a ref so a caller's inline onClose does not re-run useModalDialog's key listener.
  const onCloseRef = useRef(onClose);
  const dismissibleRef = useRef(dismissible);
  useEffect(() => {
    onCloseRef.current = onClose;
    dismissibleRef.current = dismissible;
  });

  const closeIfDismissible = useCallback(() => {
    if (dismissibleRef.current) onCloseRef.current();
  }, []);
  useModalDialog(panelRef, closeIfDismissible);
  // Android Back takes the same Cancel path as Escape.
  useBackLayer(true, closeIfDismissible);
  const { keyboardOpen } = useDialogViewportFit(panelRef);

  // After useModalDialog's effect has recorded the element to refocus on close.
  useEffect(() => {
    (initialFocusRef ?? (focusTitleOnOpen ? titleRef : null))?.current?.focus();
  }, [initialFocusRef, focusTitleOnOpen]);

  const backdropCloses = closeOnBackdropClick ?? dismissible;
  const closeOnBackdrop = (event: MouseEvent<HTMLDivElement>) => {
    if (event.target === event.currentTarget && backdropCloses && dismissible) onClose();
  };

  // Keys typed in a modal must not reach editor and app shortcuts listening on window.
  const stopKeyPropagation = (event: ReactKeyboardEvent<HTMLDivElement>) => event.stopPropagation();

  const panelClassName = ['dialog-panel', `dialog-panel--${size}`, sheet && 'dialog-panel--sheet', className]
    .filter(Boolean).join(' ');
  const backdropClassNames = [
    'dialog-backdrop', sheet && 'dialog-backdrop--sheet', keyboardOpen && 'dialog-backdrop--keyboard-open', backdropClassName,
  ].filter(Boolean).join(' ');
  const labelledBy = ariaLabelledBy ?? (title ? titleId : undefined);
  const content = <>
    {title && <h2 id={titleId} ref={titleRef} className="dialog-title" tabIndex={focusTitleOnOpen ? -1 : undefined}>{title}</h2>}
    <div className="dialog-body">{children}</div>
    {actions && <div className="dialog-actions">{actions}</div>}
  </>;
  const panelAttributes = {
    id,
    className: panelClassName,
    role,
    'aria-modal': true,
    'aria-labelledby': labelledBy,
    'aria-label': labelledBy ? undefined : ariaLabel,
    'aria-describedby': ariaDescribedBy,
    tabIndex: -1,
  } as const;

  return createPortal(
    <div
      className={backdropClassNames}
      role="presentation"
      onClick={closeOnBackdrop}
      onKeyDown={stopKeyPropagation}
    >
      {onSubmit
        ? <form ref={panelRef as RefObject<HTMLFormElement>} {...panelAttributes} onSubmit={onSubmit}>{content}</form>
        : <div ref={panelRef as RefObject<HTMLDivElement>} {...panelAttributes}>{content}</div>}
    </div>,
    document.body,
  );
}
