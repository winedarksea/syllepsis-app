// The one on-screen host for requestConfirmation / requestTextInput (lib/confirmDialogStore).
// Mounted once in App, outside the book-keyed Workspace, so it serves the BookPicker too.
// Cancel, Escape and a backdrop click all resolve as "cancelled", matching native confirm/prompt.

import { useCallback, useEffect, useId, useRef, useState, type FormEvent, type MouseEvent } from 'react';
import { createPortal } from 'react-dom';
import { useConfirmDialogStore, type PendingDialogRequest } from '../lib/confirmDialogStore';
import { useModalDialog } from './useModalDialog';
import './ConfirmDialog.css';

const DEFAULT_CONFIRM_LABEL = 'OK';

export function ConfirmDialogHost() {
  const activeRequest = useConfirmDialogStore((state) => state.pendingRequests[0]);
  if (!activeRequest) return null;
  // Keyed per request: useModalDialog sets up focus/inert once per mount, and the text field
  // must start from each request's own default.
  return <ConfirmDialogPanel key={activeRequest.requestId} request={activeRequest} />;
}

function ConfirmDialogPanel({ request }: { request: PendingDialogRequest }) {
  const dialogRef = useRef<HTMLFormElement>(null);
  const textInputRef = useRef<HTMLInputElement>(null);
  const cancelButtonRef = useRef<HTMLButtonElement>(null);
  const confirmButtonRef = useRef<HTMLButtonElement>(null);
  const messageId = useId();
  const [typedText, setTypedText] = useState(request.kind === 'text_input' ? request.defaultValue ?? '' : '');
  const destructive = request.kind === 'confirmation' && request.destructive === true;

  const cancel = useCallback(
    () => useConfirmDialogStore.getState().answerRequest(request.requestId, null),
    [request.requestId],
  );
  useModalDialog(dialogRef, cancel);

  // Declared after useModalDialog so it runs after that hook records the element to refocus on
  // close (an autoFocus attribute would focus first and be recorded instead). A destructive
  // question starts on Cancel so a stray Enter does not delete anything.
  useEffect(() => {
    if (request.kind === 'text_input') {
      textInputRef.current?.focus();
      textInputRef.current?.select();
    } else {
      (destructive ? cancelButtonRef : confirmButtonRef).current?.focus();
    }
  }, [request.kind, destructive]);

  const accept = (event: FormEvent) => {
    event.preventDefault();
    useConfirmDialogStore.getState().answerRequest(request.requestId, request.kind === 'text_input' ? typedText : true);
  };

  const cancelOnBackdropClick = (event: MouseEvent<HTMLDivElement>) => {
    if (event.target === event.currentTarget) cancel();
  };

  // Native confirm/prompt blocked the page, so editor and app shortcuts (which listen on window)
  // never saw keys meant for the dialog; stop them at the dialog to keep that.
  return createPortal(
    <div
      className="confirm-dialog-backdrop"
      role="presentation"
      onClick={cancelOnBackdropClick}
      onKeyDown={(event) => event.stopPropagation()}
    >
      <form
        ref={dialogRef}
        className={`confirm-dialog-panel${destructive ? ' confirm-dialog-destructive' : ''}`}
        role={request.kind === 'confirmation' ? 'alertdialog' : 'dialog'}
        aria-modal="true"
        aria-labelledby={messageId}
        tabIndex={-1}
        onSubmit={accept}
      >
        <p id={messageId} className="confirm-dialog-message">{request.message}</p>
        {request.kind === 'text_input' && (
          <input
            ref={textInputRef}
            className="confirm-dialog-text-input"
            type="text"
            aria-labelledby={messageId}
            value={typedText}
            onChange={(event) => setTypedText(event.target.value)}
          />
        )}
        <div className="confirm-dialog-actions">
          <button ref={cancelButtonRef} type="button" className="confirm-dialog-cancel" onClick={cancel}>
            Cancel
          </button>
          <button ref={confirmButtonRef} type="submit" className="confirm-dialog-accept">
            {request.confirmLabel ?? DEFAULT_CONFIRM_LABEL}
          </button>
        </div>
      </form>
    </div>,
    document.body,
  );
}
