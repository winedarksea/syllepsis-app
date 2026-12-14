import { useRef, useState } from 'react';
import type { PointerEvent as ReactPointerEvent, WheelEvent as ReactWheelEvent, RefObject } from 'react';
import type { GraphPoint } from './graphGeometry';
import { GRAPH_DRAG_THRESHOLD_PX } from './graphInteraction';
import {
  clientDeltaToSvgUser, clientPointToSvgUser, midpointOf, WHEEL_ZOOM_SENSITIVITY, type SvgViewBox,
} from './graphPointerMath';

// A camera with independent horizontal/vertical zoom. GraphCanvas keeps its own uniform camera;
// this hook powers TimelineCanvas, where the time axis (x) zooms separately from the stack axis (y).
// The SVG's viewBox stays fixed at 0 0 width height and the canvas projects world points itself:
// user = (world - camera) * zoom. Pointer math goes client → user through the CTM, then to world.
export interface Camera2D {
  x: number;
  y: number;
  zoomX: number;
  zoomY: number;
}

interface UseGraphCameraOptions {
  width: number;
  height: number;
  initial: Camera2D;
  minZoom?: number;
  maxZoom?: number;
}

const clampZoom = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

function zoomAt(camera: Camera2D, point: GraphPoint, zoomX: number, zoomY: number): Camera2D {
  return {
    zoomX,
    zoomY,
    x: point.x - (point.x - camera.x) * (camera.zoomX / zoomX),
    y: point.y - (point.y - camera.y) * (camera.zoomY / zoomY),
  };
}

function pointerDistance(points: GraphPoint[]): number {
  return Math.hypot(points[0].x - points[1].x, points[0].y - points[1].y);
}

export function useGraphCamera(svgRef: RefObject<SVGSVGElement | null>, options: UseGraphCameraOptions) {
  const { width, height, initial } = options;
  const minZoom = options.minZoom ?? 0.25;
  const maxZoom = options.maxZoom ?? 40;
  const [camera, setCamera] = useState<Camera2D>(initial);
  const activePointers = useRef(new Map<number, GraphPoint>());
  const dragState = useRef<{ pointerId: number; x: number; y: number } | null>(null);
  const pinchState = useRef<{ distance: number } | null>(null);
  const suppressClick = useRef(false);

  const fixedViewBox: SvgViewBox = { x: 0, y: 0, width, height };

  const clientToWorld = (client: GraphPoint): GraphPoint => {
    const svg = svgRef.current;
    if (!svg) return { x: camera.x, y: camera.y };
    const userPoint = clientPointToSvgUser(svg, client, fixedViewBox);
    return { x: camera.x + userPoint.x / camera.zoomX, y: camera.y + userPoint.y / camera.zoomY };
  };

  const onWheel = (event: ReactWheelEvent<SVGSVGElement>) => {
    event.preventDefault();
    const factor = Math.exp(-event.deltaY * WHEEL_ZOOM_SENSITIVITY);
    const point = clientToWorld({ x: event.clientX, y: event.clientY });
    setCamera((current) => (event.shiftKey
      ? zoomAt(current, point, current.zoomX, clampZoom(current.zoomY * factor, minZoom, maxZoom))
      : zoomAt(current, point, clampZoom(current.zoomX * factor, minZoom, maxZoom), current.zoomY)));
  };

  const onPointerDown = (event: ReactPointerEvent<SVGSVGElement>) => {
    event.currentTarget.setPointerCapture(event.pointerId);
    activePointers.current.set(event.pointerId, { x: event.clientX, y: event.clientY });
    suppressClick.current = false;
    if (activePointers.current.size === 1) {
      dragState.current = { pointerId: event.pointerId, x: event.clientX, y: event.clientY };
    } else if (activePointers.current.size === 2) {
      pinchState.current = { distance: pointerDistance([...activePointers.current.values()]) };
      dragState.current = null;
    }
  };

  const onPointerMove = (event: ReactPointerEvent<SVGSVGElement>) => {
    if (!activePointers.current.has(event.pointerId)) return;
    activePointers.current.set(event.pointerId, { x: event.clientX, y: event.clientY });
    if (activePointers.current.size === 2) {
      const points = [...activePointers.current.values()];
      const distance = pointerDistance(points);
      const previousDistance = pinchState.current?.distance ?? distance;
      const worldMidpoint = clientToWorld(midpointOf(points[0], points[1]));
      const ratio = distance / previousDistance;
      setCamera((current) => zoomAt(
        current,
        worldMidpoint,
        clampZoom(current.zoomX * ratio, minZoom, maxZoom),
        clampZoom(current.zoomY * ratio, minZoom, maxZoom),
      ));
      pinchState.current = { distance };
      suppressClick.current = true;
      return;
    }
    const drag = dragState.current;
    const svg = svgRef.current;
    if (!drag || drag.pointerId !== event.pointerId || !svg) return;
    const client = { x: event.clientX, y: event.clientY };
    if (Math.hypot(client.x - drag.x, client.y - drag.y) > GRAPH_DRAG_THRESHOLD_PX) suppressClick.current = true;
    const userDelta = clientDeltaToSvgUser(svg, drag, client, fixedViewBox);
    setCamera((current) => ({
      ...current,
      x: current.x - userDelta.x / current.zoomX,
      y: current.y - userDelta.y / current.zoomY,
    }));
    dragState.current = { pointerId: event.pointerId, x: event.clientX, y: event.clientY };
  };

  const onPointerEnd = (event: ReactPointerEvent<SVGSVGElement>) => {
    // A busy phone can coalesce a swipe's moves away entirely; the lift point is the last move.
    if (event.type === 'pointerup') onPointerMove(event);
    activePointers.current.delete(event.pointerId);
    if (activePointers.current.size < 2) pinchState.current = null;
    if (activePointers.current.size === 1) {
      const [pointerId, point] = [...activePointers.current.entries()][0];
      dragState.current = { pointerId, x: point.x, y: point.y };
    } else if (activePointers.current.size === 0) {
      dragState.current = null;
    }
  };

  const zoomBy = (factor: number) => {
    const center = {
      x: camera.x + width / camera.zoomX / 2,
      y: camera.y + height / camera.zoomY / 2,
    };
    setCamera((current) => zoomAt(
      current,
      center,
      clampZoom(current.zoomX * factor, minZoom, maxZoom),
      clampZoom(current.zoomY * factor, minZoom, maxZoom),
    ));
  };

  return {
    camera,
    setCamera,
    suppressClick,
    zoomBy,
    handlers: { onWheel, onPointerDown, onPointerMove, onPointerUp: onPointerEnd, onPointerCancel: onPointerEnd },
  };
}
