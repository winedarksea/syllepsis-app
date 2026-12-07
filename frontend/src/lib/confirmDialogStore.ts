// Promise-based, in-app replacements for window.confirm / window.prompt.
// Why not the native ones: in the Android WebView (Tauri/wry) window.confirm() shows its dialog but
// returns false immediately without waiting for the user, and window.prompt() returns null, so
// every confirm-gated action was silently cancelled on phones. Requests queue here and the single
// <ConfirmDialogHost /> mounted in App shows them one at a time.

import { create } from 'zustand';

export interface ConfirmationRequestOptions {
  message: string;
  /** Label of the accepting button; defaults to "OK". */
  confirmLabel?: string;
  /** Styles the accepting button with the theme's error color (deletes, discards). */
  destructive?: boolean;
}

export interface TextInputRequestOptions {
  message: string;
  defaultValue?: string;
  /** Label of the accepting button; defaults to "OK". */
  confirmLabel?: string;
}

interface PendingConfirmationRequest extends ConfirmationRequestOptions {
  kind: 'confirmation';
  requestId: number;
  resolve: (accepted: boolean) => void;
}

interface PendingTextInputRequest extends TextInputRequestOptions {
  kind: 'text_input';
  requestId: number;
  resolve: (value: string | null) => void;
}

export type PendingDialogRequest = PendingConfirmationRequest | PendingTextInputRequest;

interface ConfirmDialogState {
  /** First entry is the one on screen. */
  pendingRequests: PendingDialogRequest[];
  enqueueRequest: (request: PendingDialogRequest) => void;
  /** Settle the request on screen: `true`/typed text accepts, `null` cancels. */
  answerRequest: (requestId: number, answer: string | true | null) => void;
  /** Cancel every pending request, e.g. when the workspace that raised them closes. */
  cancelAllPendingRequests: () => void;
}

function settleAsCancelled(request: PendingDialogRequest) {
  if (request.kind === 'confirmation') request.resolve(false);
  else request.resolve(null);
}

export const useConfirmDialogStore = create<ConfirmDialogState>((set, get) => ({
  pendingRequests: [],
  enqueueRequest: (request) => set((state) => ({ pendingRequests: [...state.pendingRequests, request] })),
  answerRequest: (requestId, answer) => {
    const request = get().pendingRequests.find((candidate) => candidate.requestId === requestId);
    if (!request) return;
    set((state) => ({ pendingRequests: state.pendingRequests.filter((candidate) => candidate !== request) }));
    if (answer === null) settleAsCancelled(request);
    else if (request.kind === 'confirmation') request.resolve(true);
    else request.resolve(typeof answer === 'string' ? answer : '');
  },
  cancelAllPendingRequests: () => {
    const cancelled = get().pendingRequests;
    set({ pendingRequests: [] });
    cancelled.forEach(settleAsCancelled);
  },
}));

let nextRequestId = 1;

/** Ask a yes/no question in-app. Resolves `true` on confirm, `false` on cancel, Escape or backdrop. */
export function requestConfirmation(options: ConfirmationRequestOptions): Promise<boolean> {
  return new Promise((resolve) => {
    useConfirmDialogStore.getState().enqueueRequest({ ...options, kind: 'confirmation', requestId: nextRequestId++, resolve });
  });
}

/** Ask for one line of text in-app. Resolves the typed text, or `null` when cancelled. */
export function requestTextInput(options: TextInputRequestOptions): Promise<string | null> {
  return new Promise((resolve) => {
    useConfirmDialogStore.getState().enqueueRequest({ ...options, kind: 'text_input', requestId: nextRequestId++, resolve });
  });
}
