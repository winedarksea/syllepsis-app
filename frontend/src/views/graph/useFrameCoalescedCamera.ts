// Camera changes from pointer and wheel input, applied at most once per animation frame. A phone
// delivers several pointermoves per frame, and each used to re-render the whole map. Updates are
// queued as functions of the camera they land on, so any number queued compose exactly.
//
// The frame commits synchronously (flushSync) inside its requestAnimationFrame callback, so the new
// viewBox and the similarity canvas drawn in the same commit reach the screen in that frame.
// A gesture's end flushes at once instead: the final position must be exact, not a frame late.

import { useCallback, useEffect, useRef } from 'react';
import { flushSync } from 'react-dom';
import type { GraphCamera } from '../graphGeometry';

export type GraphCameraUpdate = (current: GraphCamera) => GraphCamera;

export interface FrameCoalescedCamera {
  queueCameraUpdate: (update: GraphCameraUpdate) => void;
  /** Applies everything queued now, in the caller's React batch. */
  flushCameraUpdates: () => void;
}

export function useFrameCoalescedCamera(
  applyCameraUpdate: (update: GraphCameraUpdate) => void,
): FrameCoalescedCamera {
  const pendingUpdates = useRef<GraphCameraUpdate[]>([]);
  const scheduledFrame = useRef<number | null>(null);
  // Read through a ref so the returned callbacks stay stable across renders.
  const applyRef = useRef(applyCameraUpdate);
  useEffect(() => {
    applyRef.current = applyCameraUpdate;
  });

  const applyPending = useCallback(() => {
    const updates = pendingUpdates.current;
    if (updates.length === 0) return;
    pendingUpdates.current = [];
    applyRef.current((current) => updates.reduce((camera, update) => update(camera), current));
  }, []);

  const cancelScheduledFrame = useCallback(() => {
    if (scheduledFrame.current === null) return;
    cancelAnimationFrame(scheduledFrame.current);
    scheduledFrame.current = null;
  }, []);

  const flushCameraUpdates = useCallback(() => {
    cancelScheduledFrame();
    applyPending();
  }, [applyPending, cancelScheduledFrame]);

  const queueCameraUpdate = useCallback((update: GraphCameraUpdate) => {
    pendingUpdates.current.push(update);
    if (typeof requestAnimationFrame !== 'function') {
      applyPending();
      return;
    }
    if (scheduledFrame.current !== null) return;
    scheduledFrame.current = requestAnimationFrame(() => {
      scheduledFrame.current = null;
      flushSync(applyPending);
    });
  }, [applyPending]);

  // Unmounted mid-gesture: drop the queued frame rather than set state on an unmounted map.
  useEffect(() => cancelScheduledFrame, [cancelScheduledFrame]);

  return { queueCameraUpdate, flushCameraUpdates };
}
