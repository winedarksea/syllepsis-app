// Queue behind requestPlaceInBook (same pattern as lib/confirmDialogStore.ts): callers await an
// outcome, the single <PlaceInBookDialogHost /> in Workspace shows one request at a time.

import { create } from 'zustand';
import type { PlaceInBookOutcome, PlaceInBookRequest } from './placeInBookTypes';

export interface PendingPlaceInBookRequest extends PlaceInBookRequest {
  requestId: number;
  resolve: (outcome: PlaceInBookOutcome) => void;
}

interface PlaceInBookDialogState {
  /** First entry is the one on screen. */
  pendingRequests: PendingPlaceInBookRequest[];
  /** Requests whose write is running, possibly after their dialog was torn down; they settle
   * with the write's real outcome, never as cancelled. */
  committingRequests: PendingPlaceInBookRequest[];
  enqueueRequest: (request: PendingPlaceInBookRequest) => void;
  /** The dialog's write started (true) or failed and the dialog is editable again (false). */
  setRequestCommitting: (requestId: number, committing: boolean) => void;
  settleRequest: (requestId: number, outcome: PlaceInBookOutcome) => void;
  /** Cancel every pending request that is not mid-write, e.g. when the workspace closes. */
  cancelAllPendingRequests: () => void;
}

const CANCELLED_OUTCOME: PlaceInBookOutcome = { kind: 'cancelled' };

export const usePlaceInBookDialogStore = create<PlaceInBookDialogState>((set, get) => ({
  pendingRequests: [],
  committingRequests: [],
  enqueueRequest: (request) => set((state) => ({ pendingRequests: [...state.pendingRequests, request] })),
  setRequestCommitting: (requestId, committing) => {
    const { pendingRequests, committingRequests } = get();
    const request = [...pendingRequests, ...committingRequests].find((candidate) => candidate.requestId === requestId);
    if (!request) return;
    const others = committingRequests.filter((candidate) => candidate !== request);
    set({ committingRequests: committing ? [...others, request] : others });
    // A failed write whose dialog was torn down meanwhile: nothing was written, so cancelled is true.
    if (!committing && !get().pendingRequests.includes(request)) request.resolve(CANCELLED_OUTCOME);
  },
  settleRequest: (requestId, outcome) => {
    const { pendingRequests, committingRequests } = get();
    const request = [...pendingRequests, ...committingRequests].find((candidate) => candidate.requestId === requestId);
    if (!request) return;
    set({
      pendingRequests: pendingRequests.filter((candidate) => candidate !== request),
      committingRequests: committingRequests.filter((candidate) => candidate !== request),
    });
    request.resolve(outcome);
  },
  cancelAllPendingRequests: () => {
    const { pendingRequests, committingRequests } = get();
    const cancelled = pendingRequests.filter((request) => !committingRequests.includes(request));
    // Mid-write requests leave the screen but stay in committingRequests until their write settles.
    set({ pendingRequests: [] });
    cancelled.forEach((request) => request.resolve(CANCELLED_OUTCOME));
  },
}));

let nextRequestId = 1;

/** Open the "Place in book" dialog for one note. Nothing is written until the writer presses the
 * dialog's primary button; Cancel, Escape and closing resolve `{ kind: 'cancelled' }`. */
export function requestPlaceInBook(request: PlaceInBookRequest): Promise<PlaceInBookOutcome> {
  return new Promise((resolve) => {
    usePlaceInBookDialogStore.getState().enqueueRequest({ ...request, requestId: nextRequestId++, resolve });
  });
}
