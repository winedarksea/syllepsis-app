import type { WorldPoint } from '../types';

// Six decimals of a degree is ~0.1 m on the ground; four decimals of a normalized image
// coordinate is 1/10000 of the image edge. Both are finer than a fingertip can place a tap.
export const GEO_TOKEN_DECIMAL_PLACES = 6;
export const IMAGE_TOKEN_DECIMAL_PLACES = 4;

/**
 * Join a `loc:` token in the core `parse_location` grammar (spatial/location.rs).
 * An empty `worldId` omits the prefix, which core resolves to the default `earth` world.
 */
export function joinWorldLocationToken(worldId: string, first: string, second: string): string {
  return worldId ? `${worldId}/${first},${second}` : `${first},${second}`;
}

/**
 * Token for a point picked on a world map. The world prefix is always written: a bare pair
 * resolves to earth, which would misplace an image-world point.
 */
export function formatWorldPointToken(worldId: string, point: WorldPoint): string {
  if (point.kind === 'geo') {
    return joinWorldLocationToken(
      worldId,
      point.lat.toFixed(GEO_TOKEN_DECIMAL_PLACES),
      point.lon.toFixed(GEO_TOKEN_DECIMAL_PLACES),
    );
  }
  return joinWorldLocationToken(
    worldId,
    point.x.toFixed(IMAGE_TOKEN_DECIMAL_PLACES),
    point.y.toFixed(IMAGE_TOKEN_DECIMAL_PLACES),
  );
}
