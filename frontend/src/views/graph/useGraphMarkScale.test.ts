import { describe, expect, it } from 'vitest';
import { GRAPH_MARK_SCALE_MAX, graphMarkScale } from './useGraphMarkScale';

describe('graph mark scale (readable labels on phones)', () => {
  it('leaves desktop-sized maps at the designed size', () => {
    expect(graphMarkScale({ width: 1000, height: 720 }, 1)).toBe(1);
    expect(graphMarkScale({ width: 1400, height: 900 }, 1)).toBe(1);
  });

  it('enlarges marks on a phone-width map so a label keeps its screen size', () => {
    // 390px wide: 0.39 screen px per graph unit, so marks grow by 1 / 0.39.
    expect(graphMarkScale({ width: 390, height: 400 }, 1)).toBeCloseTo(1 / 0.39, 5);
  });

  it('stops enlarging once zoomed in far enough', () => {
    expect(graphMarkScale({ width: 390, height: 400 }, 3)).toBe(1);
  });

  it('caps the enlargement on tiny maps and ignores an unmeasured map', () => {
    expect(graphMarkScale({ width: 50, height: 50 }, 1)).toBe(GRAPH_MARK_SCALE_MAX);
    expect(graphMarkScale(null, 1)).toBe(1);
    expect(graphMarkScale({ width: 0, height: 0 }, 1)).toBe(1);
  });
});
