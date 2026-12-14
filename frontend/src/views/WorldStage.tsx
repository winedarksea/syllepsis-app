import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { CSSProperties, PointerEvent as ReactPointerEvent, RefObject } from 'react';
import type { Overlay, OverlayRegion, SpatialTarget, WorldPoint } from '../types';
import lowDetailEarthUrl from '../assets/earth/countries-equal-earth-low.svg';
import highDetailEarthUrl from '../assets/earth/countries-equal-earth-high.svg';
import { useWorldCamera } from './useWorldCamera';
import { WorldCameraBar } from './WorldCameraBar';
import { WorldGrid } from './WorldGrid';
import { WorldPinList } from './WorldPinList';
import { worldPinLabel, worldPinListEntries } from './worldPinListEntries';
import { equalEarthInverseNormalized, equalEarthNormalized } from './worldProjection';
import { formatWorldPointToken } from '../lib/worldLocationToken';
import { PinClusterMark, TempPinMark } from './WorldPinMarks';
import { WorldPinPopover } from './WorldPinPopover';
import { SvgActivationTracker } from './graphInteraction';
import {
  screenOffsetToStagePoint, screenPixelsPerStageUnit, stagePointToScreenOffset, type StageSize,
} from './worldCameraMath';
import { clusterPinsByTouchTarget, findClusterAtPoint, type ScreenPinPosition } from './worldPinClusters';
import {
  WORLD_EARTH_STAGE_HEIGHT, WORLD_HIGH_DETAIL_EARTH_ZOOM, WORLD_PIN_TOUCH_TARGET_PX,
  WORLD_REGION_MARKER_ACTIVATION_RADIUS_PX, WORLD_STAGE_WIDTH,
} from './worldStageConfig';

// Region marker geometry in screen pixels.
const REGION_MARKER_HALF_SIZE_PX = 4;
const REGION_MARKER_BORDER_WIDTH_PX = 1.5;
const REGION_LABEL_OFFSET_X_PX = 7;
const REGION_LABEL_OFFSET_Y_PX = 4;
const IMAGE_WORLD_REGION_LABEL_SIZE_PX = 14;
const GEO_WORLD_REGION_LABEL_SIZE_PX = 11;
const MISSING_BACKDROP_LABEL_SIZE_PX = 15;

interface TempPin {
  point: WorldPoint;
  token: string;
  anchor: { clientX: number; clientY: number };
}

interface Props {
  overlay: Overlay;
  backdrop: string | null;
  showGrid: boolean;
  onOpenNote: (id: string) => void;
  onOpenCategory: (name: string) => void;
}

export function WorldStage({
  overlay, backdrop, showGrid, onOpenNote, onOpenCategory,
}: Props) {
  const world = overlay.world;
  const height = world.kind === 'image' && world.intrinsic_dimensions
    ? WORLD_STAGE_WIDTH * world.intrinsic_dimensions[1] / world.intrinsic_dimensions[0]
    : WORLD_EARTH_STAGE_HEIGHT;
  const stageSize: StageSize = useMemo(() => ({ width: WORLD_STAGE_WIDTH, height }), [height]);
  const stageRef = useRef<HTMLDivElement>(null);
  const renderedSize = useRenderedSize(stageRef);
  const cameraController = useWorldCamera(stageRef, WORLD_STAGE_WIDTH, height);
  const { camera } = cameraController;
  const activationTracker = useRef(new SvgActivationTracker());
  const [cursorLabel, setCursorLabel] = useState<string | null>(null);
  const [tempPin, setTempPin] = useState<TempPin | null>(null);
  // Pins of the last group tapped: the list shows only these until "All pins" or Reset view.
  const [pinFilter, setPinFilter] = useState<number[] | null>(null);
  const closeTempPin = useCallback(() => setTempPin(null), []);
  const pinListHeadingRef = useRef<HTMLHeadingElement>(null);
  const viewBox = `${camera.x} ${camera.y} ${WORLD_STAGE_WIDTH / camera.zoom} ${height / camera.zoom}`;
  const pixelsPerStageUnit = renderedSize.width > 0
    ? screenPixelsPerStageUnit(camera, renderedSize.width, stageSize)
    : camera.zoom;

  // The popover is anchored at the tap's viewport position; any camera move would leave it
  // pointing at the wrong place.
  useEffect(() => { setTempPin(null); }, [camera]);

  const pinStagePoints = useMemo(
    () => overlay.pins.map((pin) => project(pin.point, WORLD_STAGE_WIDTH, height)),
    [height, overlay.pins],
  );

  const clusters = useMemo(() => {
    if (renderedSize.width === 0) return [];
    const margin = WORLD_PIN_TOUCH_TARGET_PX / 2;
    const visible: ScreenPinPosition[] = [];
    pinStagePoints.forEach((stagePoint, pinIndex) => {
      const offset = stagePointToScreenOffset(stagePoint, camera, renderedSize, stageSize);
      const onScreen = offset.x >= -margin && offset.x <= renderedSize.width + margin
        && offset.y >= -margin && offset.y <= renderedSize.height + margin;
      if (onScreen) visible.push({ pinIndex, ...offset });
    });
    return clusterPinsByTouchTarget(visible, WORLD_PIN_TOUCH_TARGET_PX);
  }, [camera, pinStagePoints, renderedSize, stageSize]);

  const openTarget = (target: SpatialTarget) => {
    if (target.kind === 'note') onOpenNote(target.id);
    else onOpenCategory(target.name);
  };

  const choosePins = (pinIndices: number[]) => {
    if (pinIndices.length === 1) {
      openTarget(overlay.pins[pinIndices[0]].target);
      return;
    }
    const members = pinIndices.map((index) => pinStagePoints[index]);
    cameraController.frameBounds({
      minX: Math.min(...members.map((point) => point.x)),
      maxX: Math.max(...members.map((point) => point.x)),
      minY: Math.min(...members.map((point) => point.y)),
      maxY: Math.max(...members.map((point) => point.y)),
    });
    setPinFilter(pinIndices);
  };

  const resetView = () => {
    cameraController.reset();
    setPinFilter(null);
  };

  const screenOffsetOf = (event: Pick<ReactPointerEvent<HTMLElement>, 'currentTarget' | 'clientX' | 'clientY'>) => {
    const rectangle = event.currentTarget.getBoundingClientRect();
    return {
      offset: { x: event.clientX - rectangle.left, y: event.clientY - rectangle.top },
      size: { width: rectangle.width, height: rectangle.height },
    };
  };

  const updateCursor = (event: ReactPointerEvent<HTMLElement>) => {
    const { offset, size } = screenOffsetOf(event);
    if (size.width === 0 || size.height === 0) return;
    const stagePoint = screenOffsetToStagePoint(offset, camera, size, stageSize);
    const normalizedX = stagePoint.x / WORLD_STAGE_WIDTH;
    const normalizedY = stagePoint.y / height;
    if (world.kind === 'image') {
      setCursorLabel(`x ${normalizedX.toFixed(3)}, y ${normalizedY.toFixed(3)}`);
    } else {
      const coordinate = equalEarthInverseNormalized(normalizedX, normalizedY);
      setCursorLabel(coordinate ? `${coordinate[1].toFixed(3)}°, ${coordinate[0].toFixed(3)}°` : null);
    }
  };

  /** A tap that hit nothing returns null: that is what drops a temporary pin. */
  const activateAt = (event: ReactPointerEvent<HTMLElement>): boolean => {
    const { offset, size } = screenOffsetOf(event);
    if (size.width === 0 || size.height === 0) return false;
    const cluster = findClusterAtPoint(clusters, offset, WORLD_PIN_TOUCH_TARGET_PX / 2);
    if (cluster) {
      choosePins(cluster.pinIndices);
      return true;
    }
    const stagePoint = screenOffsetToStagePoint(offset, camera, size, stageSize);
    const containingRegion = overlay.regions.find((region) =>
      isStagePointInsideRegion(region, stagePoint, WORLD_STAGE_WIDTH, height));
    const markerRegion = containingRegion ?? overlay.regions.find((region) => {
      const markerOffset = stagePointToScreenOffset(project(region.anchor, WORLD_STAGE_WIDTH, height), camera, size, stageSize);
      return Math.hypot(markerOffset.x - offset.x, markerOffset.y - offset.y) <= WORLD_REGION_MARKER_ACTIVATION_RADIUS_PX;
    });
    if (markerRegion) {
      onOpenCategory(markerRegion.category);
      return true;
    }
    return false;
  };

  /** The world coordinate under a stage point, or `null` when the point is off the map. */
  const worldPointAtStagePoint = (stagePoint: { x: number; y: number }): WorldPoint | null => {
    const normalizedX = stagePoint.x / WORLD_STAGE_WIDTH;
    const normalizedY = stagePoint.y / height;
    // The Equal Earth inverse tolerates a sliver past ±180°, which Rust would refuse to resolve.
    const insideStage = normalizedX >= 0 && normalizedX <= 1 && normalizedY >= 0 && normalizedY <= 1;
    if (!insideStage) return null;
    if (world.kind === 'image') return { kind: 'plane', x: normalizedX, y: normalizedY };
    const coordinate = equalEarthInverseNormalized(normalizedX, normalizedY);
    return coordinate ? { kind: 'geo', lon: coordinate[0], lat: coordinate[1] } : null;
  };

  const dropTempPin = (event: ReactPointerEvent<HTMLElement>) => {
    const { offset, size } = screenOffsetOf(event);
    const point = size.width > 0 && size.height > 0
      ? worldPointAtStagePoint(screenOffsetToStagePoint(offset, camera, size, stageSize))
      : null;
    setTempPin(point && {
      point,
      token: formatWorldPointToken(world.id, point),
      anchor: { clientX: event.clientX, clientY: event.clientY },
    });
  };

  const handlePointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    // Right/middle clicks belong to the context menu: they must neither pan nor count as taps.
    if (event.pointerType === 'mouse' && event.button !== 0) return;
    cameraController.pointerHandlers.onPointerDown(event);
    activationTracker.current.pointerDown(event);
  };

  const handlePointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.pointerType === 'mouse') updateCursor(event);
    cameraController.pointerHandlers.onPointerMove(event);
    activationTracker.current.pointerMove(event);
  };

  const handlePointerUp = (event: ReactPointerEvent<HTMLDivElement>) => {
    // Pinches and drags never yield an activation point, so they cannot open a note or drop a pin.
    const activationPoint = activationTracker.current.pointerUp(event);
    // Settle the camera first: activation may frame a group, which the gesture must not undo.
    cameraController.pointerHandlers.onPointerUp(event);
    if (activationPoint && !activateAt(event)) dropTempPin(event);
  };

  const handlePointerCancel = (event: ReactPointerEvent<HTMLDivElement>) => {
    activationTracker.current.pointerCancel(event.pointerId);
    cameraController.pointerHandlers.onPointerCancel(event);
  };

  const stageUnitsPerPixel = 1 / pixelsPerStageUnit;
  const pinListEntries = useMemo(() => worldPinListEntries(overlay, pinFilter), [overlay, pinFilter]);

  return (
    <div className="wv-stage-wrap">
      <div
        ref={stageRef}
        className="wv-stage"
        style={{ '--wv-stage-aspect': WORLD_STAGE_WIDTH / height } as CSSProperties}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerCancel}
        onPointerLeave={(event) => { if (event.pointerType === 'mouse') setCursorLabel(null); }}
      >
        <svg
          className="wv-svg-stage"
          viewBox={viewBox}
          // The stage box has the stage's aspect ratio, so "none" never distorts; it keeps the
          // drawing exactly under the HTML pin layer instead of letterboxing by a sub-pixel.
          preserveAspectRatio="none"
          role="img"
          aria-label={world.display_name}
        >
          <rect className="wv-stage-background" width={WORLD_STAGE_WIDTH} height={height} />
          {world.kind === 'geo' ? (
            <>
              <image className="wv-earth-land" href={lowDetailEarthUrl} width={WORLD_STAGE_WIDTH} height={height} />
              {camera.zoom >= WORLD_HIGH_DETAIL_EARTH_ZOOM && (
                <image className="wv-earth-land wv-earth-land-high" href={highDetailEarthUrl} width={WORLD_STAGE_WIDTH} height={height} />
              )}
            </>
          ) : backdrop ? (
            <image href={backdrop} width={WORLD_STAGE_WIDTH} height={height} preserveAspectRatio="none" />
          ) : (
            <text
              className="wv-missing-backdrop"
              x={WORLD_STAGE_WIDTH / 2}
              y={height / 2}
              fontSize={MISSING_BACKDROP_LABEL_SIZE_PX * stageUnitsPerPixel}
            >
              Image asset is missing
            </text>
          )}
          {showGrid && (
            <WorldGrid
              kind={world.kind}
              width={WORLD_STAGE_WIDTH}
              height={height}
              zoom={camera.zoom}
              pixelsPerStageUnit={pixelsPerStageUnit}
            />
          )}
          {overlay.regions.map((region, index) => (
            <RegionMark
              key={`${region.category}-${index}`}
              region={region}
              width={WORLD_STAGE_WIDTH}
              height={height}
              stageUnitsPerPixel={stageUnitsPerPixel}
              imageWorld={world.kind === 'image'}
            />
          ))}
          {tempPin && (
            <TempPinMark
              position={project(tempPin.point, WORLD_STAGE_WIDTH, height)}
              stageUnitsPerPixel={stageUnitsPerPixel}
            />
          )}
        </svg>
        <div className="wv-pin-layer">
          {clusters.map((cluster) => (
            <PinClusterMark
              key={cluster.pinIndices.join(',')}
              offset={cluster}
              pinCount={cluster.pinIndices.length}
              label={markLabel(overlay.pins[cluster.pinIndices[0]].target)}
              onKeyboardActivate={() => {
                choosePins(cluster.pinIndices);
                // Framing regroups the markers, unmounting the focused one: hand focus to the
                // filtered list, which now names the group's pins.
                if (cluster.pinIndices.length > 1) pinListHeadingRef.current?.focus();
              }}
            />
          ))}
        </div>
      </div>
      {tempPin && (
        <WorldPinPopover token={tempPin.token} anchor={tempPin.anchor} onClose={closeTempPin} />
      )}
      <WorldCameraBar
        zoom={camera.zoom}
        cursorLabel={cursorLabel}
        onZoomBy={cameraController.zoomAroundCenter}
        onResetView={resetView}
      />
      <WorldPinList
        headingRef={pinListHeadingRef}
        entries={pinListEntries}
        filtered={pinFilter !== null}
        onShowAllPins={() => setPinFilter(null)}
        onOpenNote={onOpenNote}
        onOpenCategory={onOpenCategory}
      />
    </div>
  );
}

/** Size of the rendered stage box, kept current on resize. Zero until laid out (and in jsdom). */
function useRenderedSize(elementRef: RefObject<HTMLElement | null>): StageSize {
  const [size, setSize] = useState<StageSize>({ width: 0, height: 0 });
  useLayoutEffect(() => {
    const element = elementRef.current;
    if (!element) return undefined;
    const measure = () => {
      const rectangle = element.getBoundingClientRect();
      setSize((current) => (current.width === rectangle.width && current.height === rectangle.height
        ? current
        : { width: rectangle.width, height: rectangle.height }));
    };
    measure();
    if (typeof ResizeObserver === 'undefined') return undefined;
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [elementRef]);
  return size;
}

function markLabel(target: SpatialTarget): string {
  return target.kind === 'category' ? `#${worldPinLabel(target)}` : worldPinLabel(target);
}

function project(point: WorldPoint, width: number, height: number) {
  if (point.kind === 'plane') return { x: point.x * width, y: point.y * height };
  const [x, y] = equalEarthNormalized(point.lon, point.lat);
  return { x: x * width, y: y * height };
}

function isStagePointInsideRegion(
  region: OverlayRegion,
  point: { x: number; y: number },
  width: number,
  height: number,
) {
  const shape = region.region;
  if (shape.shape !== 'bounding_box') return false;
  const left = shape.x * width;
  const top = shape.y * height;
  return point.x >= left
    && point.x <= left + shape.width * width
    && point.y >= top
    && point.y <= top + shape.height * height;
}

function RegionMark({ region, width, height, stageUnitsPerPixel, imageWorld }: {
  region: OverlayRegion; width: number; height: number; stageUnitsPerPixel: number; imageWorld?: boolean;
}) {
  const shape = region.region;
  if (shape.shape === 'bounding_box') {
    return (
      <rect
        className="wv-svg-region"
        x={shape.x * width}
        y={shape.y * height}
        width={shape.width * width}
        height={shape.height * height}
        strokeWidth={REGION_MARKER_BORDER_WIDTH_PX * stageUnitsPerPixel}
      />
    );
  }
  const position = project(region.anchor, width, height);
  const half = REGION_MARKER_HALF_SIZE_PX * stageUnitsPerPixel;
  const labelSize = imageWorld ? IMAGE_WORLD_REGION_LABEL_SIZE_PX : GEO_WORLD_REGION_LABEL_SIZE_PX;
  return (
    <g className="wv-svg-region-marker" transform={`translate(${position.x} ${position.y})`}>
      <rect x={-half} y={-half} width={half * 2} height={half * 2} />
      <text
        x={REGION_LABEL_OFFSET_X_PX * stageUnitsPerPixel}
        y={REGION_LABEL_OFFSET_Y_PX * stageUnitsPerPixel}
        fontSize={labelSize * stageUnitsPerPixel}
      >
        #{region.category}
      </text>
    </g>
  );
}
