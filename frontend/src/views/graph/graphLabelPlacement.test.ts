import { describe, expect, it } from 'vitest';
import type { GraphPoint } from '../graphGeometry';
import type { GraphRect } from './graphViewport';
import {
  placeGraphLabels, sideOffset, wrapTitleInTwo,
  type GraphLabelPlacementOptions, type GraphLabelRequest, type GraphLabelSide, type PlacedGraphLabel,
} from './graphLabelPlacement';

const CHARACTER_WIDTH = 7;
const LINE_HEIGHT = 16;
const PADDING_LOCAL = 3;
const CLEARANCE = 6;
const NOTE_FONT = 'note';
const ANCHOR: GraphPoint = { x: 500, y: 300 };
const WIDE_BOUNDS: GraphRect = { left: -10000, top: -10000, right: 10000, bottom: 10000 };
/** Only fits a 17-character title as two lines on the right of the anchor. */
const NARROW_BOUNDS: GraphRect = { left: 380, top: 200, right: 620, bottom: 400 };
const ALL_SIDES: GraphLabelSide[] = [
  'right', 'left', 'above', 'below', 'above-right', 'above-left', 'below-right', 'below-left',
];
/** Restricting to horizontal sides stops the diagonal and vertical sides from rescuing a label. */
const HORIZONTAL_SIDES: GraphLabelSide[] = ['right', 'left'];

const measurement = {
  measureText: (text: string) => text.length * CHARACTER_WIDTH,
  lineHeight: () => LINE_HEIGHT,
};

function labelRequest(key: string, text: string, overrides: Partial<GraphLabelRequest> = {}): GraphLabelRequest {
  return {
    key, anchor: ANCHOR, text, font: NOTE_FONT, clearance: CLEARANCE, sides: ALL_SIDES,
    canWrap: false, canTruncate: false, ...overrides,
  };
}

function place(requests: GraphLabelRequest[], overrides: Partial<GraphLabelPlacementOptions> = {}) {
  return placeGraphLabels(requests, {
    bounds: WIDE_BOUNDS, unitsPerLocal: 1, obstacles: [], paddingLocal: PADDING_LOCAL, ...measurement, ...overrides,
  });
}

/** The unpadded graph-space box a placed label occupies, as the canvas draws it. */
function graphBoxOf(label: PlacedGraphLabel, anchor: GraphPoint, unitsPerLocal: number): GraphRect {
  const left = anchor.x + label.left * unitsPerLocal;
  const top = anchor.y + label.top * unitsPerLocal;
  return {
    left,
    top,
    right: left + label.width * unitsPerLocal,
    bottom: top + label.lines.length * label.lineHeight * unitsPerLocal,
  };
}

function boxesOverlap(a: GraphRect, b: GraphRect): boolean {
  return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
}

describe('placeGraphLabels: side selection', () => {
  it('takes the first free side in the requested order', () => {
    const [label] = place([labelRequest('a', 'Note', { sides: ['above', 'right', 'left'] })]);

    expect(label.side).toBe('above');
  });

  it('skips a side whose box would hit an obstacle and takes the next free side', () => {
    // Blocks the right-hand slot (padded box x 503..537, y 289..311).
    const obstacle: GraphRect = { left: 505, top: 280, right: 540, bottom: 320 };

    const [label] = place([labelRequest('a', 'Note', { sides: HORIZONTAL_SIDES })], { obstacles: [obstacle] });

    expect(label.side).toBe('left');
  });

  it('keeps a remembered side while it is still free, even if an earlier side is also free', () => {
    const previous = new Map([['a', { side: 'below' as const, wrapped: false }]]);

    const [label] = place([labelRequest('a', 'Note', { sides: ['right', 'below'] })], { previous });

    expect(label.side).toBe('below');
  });

  it('falls back to the first free side when the remembered side is blocked', () => {
    // Covers the below-side slot (padded box x 483..517, y 303..325) but not the right-side one.
    const obstacle: GraphRect = { left: 480, top: 318, right: 520, bottom: 340 };
    const previous = new Map([['a', { side: 'below' as const, wrapped: false }]]);

    const [label] = place([labelRequest('a', 'Note', { sides: ['right', 'below'] })], { obstacles: [obstacle], previous });

    expect(label.side).toBe('right');
  });
});

describe('placeGraphLabels: collisions', () => {
  it('does not place two nearby labels on overlapping boxes', () => {
    // B's anchor sits just inside A's right-hand title box (x 503..621, y 289..311), so B must move.
    const anchorA: GraphPoint = { x: 500, y: 300 };
    const anchorB: GraphPoint = { x: 505, y: 312 };
    const placed = place([
      labelRequest('a', 'Alpha node title', { anchor: anchorA }),
      labelRequest('b', 'Beta node title', { anchor: anchorB }),
    ]);

    expect(placed.map((label) => label.key)).toEqual(['a', 'b']);
    const [first, second] = placed;
    // B's left-side box ends at x 502, just short of A's right-hand box (starts at x 503).
    expect(second.side).toBe('left');
    expect(boxesOverlap(graphBoxOf(first, anchorA, 1), graphBoxOf(second, anchorB, 1))).toBe(false);
  });

  it('keeps placed label boxes clear of node obstacles', () => {
    // Blocks the right-hand slot; the label must land on another side without touching it.
    const obstacle: GraphRect = { left: 505, top: 280, right: 540, bottom: 320 };

    const placed = place([labelRequest('a', 'Note')], { obstacles: [obstacle] });

    expect(placed).toHaveLength(1);
    expect(boxesOverlap(graphBoxOf(placed[0], ANCHOR, 1), obstacle)).toBe(false);
  });

  it('scales the padding by unitsPerLocal, so a zoomed canvas keeps the same clearance', () => {
    // At 2.5 graph units per local unit the right slot's padded edge reaches x = 592.5,
    // so an obstacle starting at x = 588 blocks it even though the unpadded label ends at 585.
    const obstacle: GraphRect = { left: 588, top: 250, right: 650, bottom: 350 };

    const placed = place([labelRequest('a', 'Note', { sides: HORIZONTAL_SIDES })], { unitsPerLocal: 2.5, obstacles: [obstacle] });

    const [label] = placed;
    expect(label.side).toBe('left');
    expect(label.width).toBe(4 * CHARACTER_WIDTH);
    const box = graphBoxOf(label, ANCHOR, 2.5);
    expect(box.left).toBeCloseTo(500 - (4 * CHARACTER_WIDTH + CLEARANCE) * 2.5, 6);
    expect(box.right).toBeCloseTo(box.left + 4 * CHARACTER_WIDTH * 2.5, 6);
  });

  it('gives priority to the earlier request when two compete for the only free space', () => {
    const onlyRightSide = { sides: ['right' as const] };

    const firstWins = place([labelRequest('first', 'Node', onlyRightSide), labelRequest('second', 'Node', onlyRightSide)]);
    const secondWins = place([labelRequest('second', 'Node', onlyRightSide), labelRequest('first', 'Node', onlyRightSide)]);

    expect(firstWins.map((label) => label.key)).toEqual(['first']);
    expect(secondWins.map((label) => label.key)).toEqual(['second']);
  });
});

describe('placeGraphLabels: wrapping, truncation and omission', () => {
  it('wraps to two lines when no single-line side fits', () => {
    // Single line (119 px) fits neither side; two lines (63 px wide) fit on the right.
    const [label] = place([labelRequest('a', 'Sourdough starter', { sides: HORIZONTAL_SIDES, canWrap: true })], {
      bounds: NARROW_BOUNDS,
    });

    expect(label.wrapped).toBe(true);
    expect(label.lines).toEqual(['Sourdough', 'starter']);
    expect(label.side).toBe('right');
  });

  it('omits a title that only fits as two lines when wrapping is not allowed', () => {
    const placed = place([labelRequest('a', 'Sourdough starter', { sides: HORIZONTAL_SIDES })], { bounds: NARROW_BOUNDS });

    expect(placed).toEqual([]);
  });

  it('omits a single word that cannot fit on any side', () => {
    const placed = place([labelRequest('a', 'Supercalifragilistic', { sides: HORIZONTAL_SIDES, canWrap: true })], {
      bounds: NARROW_BOUNDS,
    });

    expect(placed).toEqual([]);
  });

  it('truncates with an ellipsis when even the two-line wrap fails', () => {
    // 'Supercalifragi…' is the longest prefix whose 15 characters (105 px) fit on the right.
    const [label] = place([labelRequest('a', 'Supercalifragilistic expialidocious', {
      sides: HORIZONTAL_SIDES, canWrap: true, canTruncate: true,
    })], { bounds: NARROW_BOUNDS });

    expect(label.wrapped).toBe(false);
    expect(label.lines).toEqual(['Supercalifragi…']);
    expect(label.lines[0].endsWith('…')).toBe(true);
  });

  it('places a blocked label on sides[0] when force is set', () => {
    const coveringObstacle: GraphRect = { left: 0, top: 0, right: 1000, bottom: 1000 };
    const request = labelRequest('a', 'Note', { sides: HORIZONTAL_SIDES, force: true });

    const forced = place([request], { obstacles: [coveringObstacle] });
    const unforced = place([{ ...request, force: false }], { obstacles: [coveringObstacle] });

    expect(forced).toHaveLength(1);
    expect(forced[0].side).toBe('right');
    expect(forced[0].lines).toEqual(['Note']);
    expect(unforced).toEqual([]);
  });

  it('never places a label box outside the bounds', () => {
    const bounds: GraphRect = { left: 0, top: 0, right: 200, bottom: 200 };
    const anchorGrid: GraphPoint[] = [0, 50, 100, 150, 200].flatMap((x) => [0, 50, 100, 150, 200].map((y) => ({ x, y })));

    for (const anchor of anchorGrid) {
      const placed = place([labelRequest('a', 'Label', { anchor, canTruncate: true })], { bounds });
      for (const label of placed) {
        const box = graphBoxOf(label, anchor, 1);
        expect(box.left).toBeGreaterThanOrEqual(bounds.left);
        expect(box.top).toBeGreaterThanOrEqual(bounds.top);
        expect(box.right).toBeLessThanOrEqual(bounds.right);
        expect(box.bottom).toBeLessThanOrEqual(bounds.bottom);
      }
    }
  });
});

describe('wrapTitleInTwo', () => {
  it('splits a two-word title at its only space', () => {
    expect(wrapTitleInTwo('Sourdough starter')).toEqual(['Sourdough', 'starter']);
  });

  it('splits at the space nearest the middle', () => {
    // Spaces at index 4 and 10 in an 18-character title; 10 is one character from the middle, 4 is five away.
    expect(wrapTitleInTwo('Long field journal')).toEqual(['Long field', 'journal']);
  });

  it('returns null for a single word', () => {
    expect(wrapTitleInTwo('Notebook')).toBeNull();
  });
});

describe('sideOffset', () => {
  const WIDTH = 50;
  const HEIGHT = 16;

  it('places a left label beyond the anchor, vertically centred', () => {
    expect(sideOffset('left', WIDTH, HEIGHT, CLEARANCE)).toEqual({ left: -WIDTH - CLEARANCE, top: -HEIGHT / 2 });
  });

  it('places an above label over the anchor, horizontally centred', () => {
    expect(sideOffset('above', WIDTH, HEIGHT, CLEARANCE)).toEqual({ left: -WIDTH / 2, top: -HEIGHT - CLEARANCE });
  });
});
