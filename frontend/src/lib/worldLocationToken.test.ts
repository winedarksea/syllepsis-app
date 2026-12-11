import { describe, expect, it } from 'vitest';
import {
  formatWorldPointToken, GEO_TOKEN_DECIMAL_PLACES, IMAGE_TOKEN_DECIMAL_PLACES, joinWorldLocationToken,
} from './worldLocationToken';

// Mirrors the numeric-pair branch of core `parse_location` (spatial/location.rs), whose test
// `parses_world_pin_copy_tokens` parses these same sample strings.
function parsePairToken(token: string) {
  const [world, pair] = token.split('/');
  const [first, second] = pair.split(',').map(Number);
  return { world, first, second };
}

describe('world location tokens', () => {
  it('formats geo points as lat,long with the world prefix and round-trips', () => {
    const token = formatWorldPointToken('earth', { kind: 'geo', lat: 47.6062, lon: -122.3321 });
    expect(token).toBe('earth/47.606200,-122.332100');
    const parsed = parsePairToken(token);
    expect(parsed.world).toBe('earth');
    expect(parsed.first).toBeCloseTo(47.6062, GEO_TOKEN_DECIMAL_PLACES);
    expect(parsed.second).toBeCloseTo(-122.3321, GEO_TOKEN_DECIMAL_PLACES);
  });

  it('formats image points as normalized x,y with the world prefix and round-trips', () => {
    const token = formatWorldPointToken('firstfloor', { kind: 'plane', x: 0.42, y: 0.31 });
    expect(token).toBe('firstfloor/0.4200,0.3100');
    const parsed = parsePairToken(token);
    expect(parsed.world).toBe('firstfloor');
    expect(parsed.first).toBeCloseTo(0.42, IMAGE_TOKEN_DECIMAL_PLACES);
    expect(parsed.second).toBeCloseTo(0.31, IMAGE_TOKEN_DECIMAL_PLACES);
  });

  it('omits the prefix only when no world is chosen', () => {
    expect(joinWorldLocationToken('', '1', '2')).toBe('1,2');
    expect(joinWorldLocationToken('map', '1', '2')).toBe('map/1,2');
  });
});
