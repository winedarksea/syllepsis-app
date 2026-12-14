import type { CSSProperties, MouseEvent as ReactMouseEvent } from 'react';
import { WORLD_PIN_DOT_DIAMETER_PX, WORLD_PIN_TOUCH_TARGET_PX } from './worldStageConfig';

// Temp-pin geometry in screen pixels; converted to stage units with the current pixel scale.
const TEMP_PIN_RADIUS_PX = 9;
const TEMP_PIN_CROSSHAIR_REACH_PX = 14;
const TEMP_PIN_STROKE_WIDTH_PX = 2;

type StagePosition = { x: number; y: number };

/** One pin, or a numbered group of pins whose touch targets overlap, laid over the map as an
 * HTML button so it has a real focusable target. Pointer taps are resolved by the stage (which
 * also pans and pinches); the button's own click only answers keyboard activation. */
export function PinClusterMark({ offset, pinCount, label, onKeyboardActivate }: {
  /** Pixels from the stage's top-left corner. */
  offset: StagePosition;
  pinCount: number;
  /** Title of a single pin; ignored for groups. */
  label: string;
  onKeyboardActivate: () => void;
}) {
  const grouped = pinCount > 1;
  const handleClick = (event: ReactMouseEvent<HTMLButtonElement>) => {
    // detail 0 = keyboard (Enter/Space). Pointer clicks were already handled at pointerup.
    if (event.detail === 0) onKeyboardActivate();
  };
  const style = {
    left: offset.x,
    top: offset.y,
    '--wv-pin-target': `${WORLD_PIN_TOUCH_TARGET_PX}px`,
    '--wv-pin-dot': `${WORLD_PIN_DOT_DIAMETER_PX}px`,
  } as CSSProperties;
  return (
    <button
      type="button"
      className={`wv-pin-mark${grouped ? ' wv-pin-mark--group' : ''}`}
      style={style}
      aria-label={grouped ? `Choose from ${pinCount} pins` : label}
      onClick={handleClick}
    >
      <span className="wv-pin-dot" aria-hidden="true">{grouped ? pinCount : null}</span>
      {!grouped && <span className="wv-pin-hover-label" aria-hidden="true">{label}</span>}
    </button>
  );
}

/** Marker for a point the user tapped but has not saved anywhere: a hollow ring with a crosshair. */
export function TempPinMark({ position, stageUnitsPerPixel }: { position: StagePosition; stageUnitsPerPixel: number }) {
  const reach = TEMP_PIN_CROSSHAIR_REACH_PX * stageUnitsPerPixel;
  return (
    <g
      className="wv-svg-temp-pin"
      data-testid="world-temp-pin"
      transform={`translate(${position.x} ${position.y})`}
      strokeWidth={TEMP_PIN_STROKE_WIDTH_PX * stageUnitsPerPixel}
    >
      <circle r={TEMP_PIN_RADIUS_PX * stageUnitsPerPixel} />
      <line x1={-reach} x2={reach} y1={0} y2={0} />
      <line x1={0} x2={0} y1={-reach} y2={reach} />
    </g>
  );
}
