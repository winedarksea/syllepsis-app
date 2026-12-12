// The one on-screen host for requestPlaceInBook, mounted in Workspace: requests are book-scoped,
// so leaving the book (unmounting the workspace) cancels any still pending.

import { useCallback, useEffect } from 'react';
import { PlaceInBookDialog } from './PlaceInBookDialog';
import { usePlaceInBookDialogStore } from './placeInBookDialogStore';
import type { PlaceInBookOutcome } from './placeInBookTypes';

export function PlaceInBookDialogHost() {
  const activeRequest = usePlaceInBookDialogStore((state) => state.pendingRequests[0]);
  useEffect(() => () => usePlaceInBookDialogStore.getState().cancelAllPendingRequests(), []);
  const requestId = activeRequest?.requestId;
  const settle = useCallback((outcome: PlaceInBookOutcome) => {
    if (requestId !== undefined) usePlaceInBookDialogStore.getState().settleRequest(requestId, outcome);
  }, [requestId]);
  const setCommitting = useCallback((committing: boolean) => {
    if (requestId !== undefined) usePlaceInBookDialogStore.getState().setRequestCommitting(requestId, committing);
  }, [requestId]);
  if (!activeRequest) return null;
  // Keyed per request: each request starts from its own suggestion and a fresh draft.
  return <PlaceInBookDialog key={activeRequest.requestId} request={activeRequest} onSettle={settle} onCommittingChange={setCommitting} />;
}
