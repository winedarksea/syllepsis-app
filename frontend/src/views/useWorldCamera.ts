import { useCallback, useEffect, useRef, useState } from 'react';
import type { PointerEvent as ReactPointerEvent, RefObject } from 'react';
import {
  cameraForPointerGesture, clampWorldCamera, FITTED_WORLD_CAMERA, frameWorldStageBounds, zoomWorldCameraAt,
  type PointerGestureGeometry, type StageBounds, type StageSize, type WorldCamera,
} from './worldCameraMath';
import { WORLD_WHEEL_ZOOM_SENSITIVITY } from './worldStageConfig';
import { GRAPH_DRAG_THRESHOLD_PX } from './graphInteraction';

export type { WorldCamera } from './worldCameraMath';

interface PointerGesture {
  origin: PointerGestureGeometry;
  base: WorldCamera;
  /** Rendered stage box, read once per gesture: layout does not change mid-pinch. */
  stageRect: DOMRect;
  /** False until a lone pointer leaves the tap slop, so a tap's jitter never pans. */
  moving: boolean;
}

// Pan and pinch over the stage element. Every change in the pointer count rebases the gesture on
// the current camera, so lifting one finger of a pinch hands over to a one-finger pan instead of
// jumping. Taps are decided separately (SvgActivationTracker); this hook only moves the camera.
export function useWorldCamera(stageRef: RefObject<HTMLElement | null>, stageWidth: number, stageHeight: number) {
  const [camera, setCameraState] = useState<WorldCamera>(FITTED_WORLD_CAMERA);
  const cameraRef = useRef(camera);
  const activePointers = useRef(new Map<number, { clientX: number; clientY: number }>());
  const gesture = useRef<PointerGesture | null>(null);
  const stageSize: StageSize = { width: stageWidth, height: stageHeight };
  const stageSizeRef = useRef(stageSize);
  stageSizeRef.current = stageSize;

  const setCamera = useCallback((next: WorldCamera) => {
    const clamped = clampWorldCamera(next, stageSizeRef.current);
    const previous = cameraRef.current;
    // A tap re-applies the unchanged gesture on pointerup; a fresh object would read as a camera
    // move and close the temporary pin that tap just dropped.
    if (clamped.x === previous.x && clamped.y === previous.y && clamped.zoom === previous.zoom) return;
    cameraRef.current = clamped;
    setCameraState(clamped);
  }, []);

  const gestureGeometry = (stageRect: DOMRect): PointerGestureGeometry => {
    const [first, second] = [...activePointers.current.values()];
    const firstOffset = { x: first.clientX - stageRect.left, y: first.clientY - stageRect.top };
    if (!second) return { ...firstOffset, spread: 0 };
    const secondOffset = { x: second.clientX - stageRect.left, y: second.clientY - stageRect.top };
    return {
      x: (firstOffset.x + secondOffset.x) / 2,
      y: (firstOffset.y + secondOffset.y) / 2,
      spread: Math.hypot(firstOffset.x - secondOffset.x, firstOffset.y - secondOffset.y),
    };
  };

  const rebaseGesture = () => {
    const stage = stageRef.current;
    if (!stage || activePointers.current.size === 0) {
      gesture.current = null;
      return;
    }
    const stageRect = stage.getBoundingClientRect();
    // Any pointer-count change mid-gesture means a pinch is or was under way: no longer a tap.
    const moving = gesture.current !== null || activePointers.current.size > 1;
    gesture.current = { origin: gestureGeometry(stageRect), base: cameraRef.current, stageRect, moving };
  };

  const onPointerDown = (event: ReactPointerEvent<HTMLElement>) => {
    if (event.pointerType === 'mouse' && event.button !== 0) return;
    event.currentTarget.setPointerCapture?.(event.pointerId);
    activePointers.current.set(event.pointerId, { clientX: event.clientX, clientY: event.clientY });
    rebaseGesture();
  };

  const onPointerMove = (event: ReactPointerEvent<HTMLElement>) => {
    if (!activePointers.current.has(event.pointerId)) return;
    activePointers.current.set(event.pointerId, { clientX: event.clientX, clientY: event.clientY });
    const current = gesture.current;
    if (!current || current.stageRect.width === 0 || current.stageRect.height === 0) return;
    const geometry = gestureGeometry(current.stageRect);
    if (!current.moving) {
      // Same slop as SvgActivationTracker: what it still counts as a tap must not move the map.
      if (Math.hypot(geometry.x - current.origin.x, geometry.y - current.origin.y) <= GRAPH_DRAG_THRESHOLD_PX) return;
      current.moving = true;
    }
    setCamera(cameraForPointerGesture(
      current.base,
      current.origin,
      geometry,
      { width: current.stageRect.width, height: current.stageRect.height },
      stageSizeRef.current,
    ));
  };

  const onPointerEnd = (event: ReactPointerEvent<HTMLElement>) => {
    if (!activePointers.current.has(event.pointerId)) return;
    // A busy phone can coalesce a swipe's moves away entirely; the lift point is the last move.
    if (event.type === 'pointerup') onPointerMove(event);
    activePointers.current.delete(event.pointerId);
    if (event.currentTarget.hasPointerCapture?.(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    rebaseGesture();
  };

  // React registers wheel listeners as passive, where preventDefault is ignored and the page
  // would scroll under the zoom; a native listener can claim the wheel.
  useEffect(() => {
    const stage = stageRef.current;
    if (!stage) return undefined;
    const zoomOnWheel = (event: WheelEvent) => {
      event.preventDefault();
      const stageRect = stage.getBoundingClientRect();
      if (stageRect.width === 0 || stageRect.height === 0) return;
      setCamera(zoomWorldCameraAt(
        cameraRef.current,
        Math.exp(-event.deltaY * WORLD_WHEEL_ZOOM_SENSITIVITY),
        (event.clientX - stageRect.left) / stageRect.width,
        (event.clientY - stageRect.top) / stageRect.height,
        stageSizeRef.current,
      ));
    };
    stage.addEventListener('wheel', zoomOnWheel, { passive: false });
    return () => stage.removeEventListener('wheel', zoomOnWheel);
  }, [setCamera, stageRef]);

  const zoomAroundCenter = useCallback((factor: number) => {
    setCamera(zoomWorldCameraAt(cameraRef.current, factor, 0.5, 0.5, stageSizeRef.current));
  }, [setCamera]);

  const frameBounds = useCallback((bounds: StageBounds) => {
    setCamera(frameWorldStageBounds(cameraRef.current, bounds, stageSizeRef.current));
  }, [setCamera]);

  const reset = useCallback(() => setCamera(FITTED_WORLD_CAMERA), [setCamera]);

  return {
    camera,
    reset,
    zoomAroundCenter,
    frameBounds,
    pointerHandlers: {
      onPointerDown,
      onPointerMove,
      onPointerUp: onPointerEnd,
      onPointerCancel: onPointerEnd,
    },
  };
}
