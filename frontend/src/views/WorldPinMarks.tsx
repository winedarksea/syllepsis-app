// Pin dot geometry in screen pixels. Every size is divided by camera zoom so dots keep a
// constant on-screen size while the viewBox scales underneath them.
const PIN_DOT_RADIUS_PX = 8;
// Two contrasting rings (light inside, dark outside) keep the accent dot legible on both
// pale image backdrops and the dark earth landmass.
const PIN_LIGHT_RING_WIDTH_PX = 2;
const PIN_DARK_RING_WIDTH_PX = 1.5;
const PIN_LABEL_OFFSET_X_PX = 10;
const PIN_LABEL_OFFSET_Y_PX = -9;
const IMAGE_WORLD_PIN_LABEL_SIZE_PX = 15;
const GEO_WORLD_PIN_LABEL_SIZE_PX = 12;
const TEMP_PIN_RADIUS_PX = 9;
const TEMP_PIN_CROSSHAIR_REACH_PX = 14;
const TEMP_PIN_STROKE_WIDTH_PX = 2;

type StagePosition = { x: number; y: number };

export function PinMark({ position, label, zoom, imageWorld }: {
  position: StagePosition; label: string; zoom: number; imageWorld: boolean;
}) {
  const labelSize = imageWorld ? IMAGE_WORLD_PIN_LABEL_SIZE_PX : GEO_WORLD_PIN_LABEL_SIZE_PX;
  // The dark ring is centred just outside the light ring's outer edge so the two never overlap.
  const darkRingRadius = PIN_DOT_RADIUS_PX + PIN_LIGHT_RING_WIDTH_PX / 2 + PIN_DARK_RING_WIDTH_PX / 2;
  return (
    <g className="wv-svg-pin" transform={`translate(${position.x} ${position.y})`}>
      <circle className="wv-svg-pin-halo" r={darkRingRadius / zoom} strokeWidth={PIN_DARK_RING_WIDTH_PX / zoom} />
      <circle className="wv-svg-pin-dot" r={PIN_DOT_RADIUS_PX / zoom} strokeWidth={PIN_LIGHT_RING_WIDTH_PX / zoom} />
      <text x={PIN_LABEL_OFFSET_X_PX / zoom} y={PIN_LABEL_OFFSET_Y_PX / zoom} fontSize={labelSize / zoom}>
        {label || '(untitled)'}
      </text>
    </g>
  );
}

/** Marker for a point the user tapped but has not saved anywhere: a hollow ring with a crosshair. */
export function TempPinMark({ position, zoom }: { position: StagePosition; zoom: number }) {
  const reach = TEMP_PIN_CROSSHAIR_REACH_PX / zoom;
  return (
    <g
      className="wv-svg-temp-pin"
      data-testid="world-temp-pin"
      transform={`translate(${position.x} ${position.y})`}
      strokeWidth={TEMP_PIN_STROKE_WIDTH_PX / zoom}
    >
      <circle r={TEMP_PIN_RADIUS_PX / zoom} />
      <line x1={-reach} x2={reach} y1={0} y2={0} />
      <line x1={0} x2={0} y1={-reach} y2={reach} />
    </g>
  );
}
