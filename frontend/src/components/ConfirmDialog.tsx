// The one on-screen host for requestConfirmation / requestTextInput (lib/confirmDialogStore).
// Mounted once in App, outside the book-keyed Workspace, so it serves the BookPicker too.
// Cancel, Escape and a backdrop click all resolve as "cancelled", matching native confirm/prompt.

import { useCallback, useEffect, useId, useRef, useState, type FormEvent } from 'react';
import { useConfirmDialogStore, type PendingDialogRequest } from '../lib/confirmDialogStore';
import { Dialog } from './Dialog';
import './ConfirmDialog.css';

const DEFAULT_CONFIRM_LABEL = 'OK';

export function ConfirmDialogHost() {
  const activeRequest = useConfirmDialogStore((state) => state.pendingRequests[0]);
  if (!activeRequest) return null;
  // Keyed per request: the Dialog sets up focus/inert once per mount, and the text field must
  // start from each request's own default.
  return <ConfirmDialogPanel key={activeRequest.requestId} request={activeRequest} />;
}

function ConfirmDialogPanel({ request }: { request: PendingDialogRequest }) {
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

  // Runs after the Dialog's own effects (child effects run first), so the Dialog has already
  // recorded the element to refocus on close. A destructive question starts on Cancel so a stray
  // Enter does not delete anything.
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

  return (
    <Dialog
      open
      onClose={cancel}
      onSubmit={accept}
      role={request.kind === 'confirmation' ? 'alertdialog' : 'dialog'}
      ariaLabelledBy={messageId}
      size="sm"
      className={`confirm-dialog-panel${destructive ? ' confirm-dialog-destructive' : ''}`}
      backdropClassName="confirm-dialog-backdrop"
      actions={<>
        <button ref={cancelButtonRef} type="button" className="btn confirm-dialog-cancel" onClick={cancel}>
          Cancel
        </button>
        <button ref={confirmButtonRef} type="submit" className={destructive ? 'btn btn--danger btn--primary confirm-dialog-accept' : 'btn btn--primary confirm-dialog-accept'}>
          {request.confirmLabel ?? DEFAULT_CONFIRM_LABEL}
        </button>
      </>}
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
    </Dialog>
  );
}
