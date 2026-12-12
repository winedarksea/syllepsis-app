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
  enqueueRequest: (request: PendingPlaceInBookRequest) => void;
  settleRequest: (requestId: number, outcome: PlaceInBookOutcome) => void;
  /** Cancel every pending request, e.g. when the workspace that raised them closes. */
  cancelAllPendingRequests: () => void;
}

const CANCELLED_OUTCOME: PlaceInBookOutcome = { kind: 'cancelled' };

export const usePlaceInBookDialogStore = create<PlaceInBookDialogState>((set, get) => ({
  pendingRequests: [],
  enqueueRequest: (request) => set((state) => ({ pendingRequests: [...state.pendingRequests, request] })),
  settleRequest: (requestId, outcome) => {
    const request = get().pendingRequests.find((candidate) => candidate.requestId === requestId);
    if (!request) return;
    set((state) => ({ pendingRequests: state.pendingRequests.filter((candidate) => candidate !== request) }));
    request.resolve(outcome);
  },
  cancelAllPendingRequests: () => {
    const cancelled = get().pendingRequests;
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
