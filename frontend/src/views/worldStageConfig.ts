// Operational constants for the Worlds map. Sizes are CSS pixels on screen, not stage units:
// the stage SVG is 1200 units wide but renders ~360 px wide on a phone, so stage-unit sizes
// shrank pins to ~4.5 px there.

/** Logical stage width in SVG user units; height follows the world's aspect ratio. */
export const WORLD_STAGE_WIDTH = 1200;
/** Equal Earth stage height for WORLD_STAGE_WIDTH. */
export const WORLD_EARTH_STAGE_HEIGHT = 620;

export const WORLD_MIN_ZOOM = 1;
export const WORLD_MAX_ZOOM = 12;
/** Factor applied by the − and + buttons. */
export const WORLD_ZOOM_BUTTON_FACTOR = 2;
/** Wheel zoom factor per deltaY unit: factor = exp(-deltaY * this). */
export const WORLD_WHEEL_ZOOM_SENSITIVITY = 0.0015;
/** Above this zoom the Earth backdrop swaps in its high-detail coastline. */
export const WORLD_HIGH_DETAIL_EARTH_ZOOM = 2.2;

/** Visible pin dot diameter. */
export const WORLD_PIN_DOT_DIAMETER_PX = 12;
/** Pin touch target. Pins whose targets overlap are grouped into one numbered marker, so every
 * marker on screen owns a full-size, unambiguous target. */
export const WORLD_PIN_TOUCH_TARGET_PX = 44;
/** Point-region (category anchor) marker activation radius. */
export const WORLD_REGION_MARKER_ACTIVATION_RADIUS_PX = 14;

/** Tapping a group frames its pins in this fraction of the stage, leaving room around them. */
export const WORLD_GROUP_FRAME_WIDTH_FRACTION = 0.72;
export const WORLD_GROUP_FRAME_HEIGHT_FRACTION = 0.66;
