import { describe, expect, it } from 'vitest';
import { ANCHORED_POPOVER_CONFIG, computeAnchoredPopoverPosition } from './anchoredPopoverPosition';

const GAP = ANCHORED_POPOVER_CONFIG.viewportEdgeGapPixels;
const A03S_VIEWPORT = { width: 384, height: 601, offsetTop: 0 };
const MENU_WIDTH = 200;
const MENU_HEIGHT = 240;

function triggerAt(top: number, left: number, size = 44) {
  return { top, bottom: top + size, left, right: left + size };
}

describe('computeAnchoredPopoverPosition', () => {
  it('opens below the trigger, lined up with its end edge, when there is room', () => {
    const anchor = triggerAt(100, 300);
    const placement = computeAnchoredPopoverPosition({
      anchor, popoverWidth: MENU_WIDTH, popoverHeight: MENU_HEIGHT, viewport: A03S_VIEWPORT, align: 'end',
    });
    expect(placement).toMatchObject({ side: 'below', top: anchor.bottom + GAP, left: anchor.right - MENU_WIDTH });
    expect(placement.maxHeight).toBe(A03S_VIEWPORT.height - anchor.bottom - GAP * 2);
  });

  it('flips above a trigger near the bottom and ends just above it', () => {
    const anchor = triggerAt(540, 300);
    const placement = computeAnchoredPopoverPosition({
      anchor, popoverWidth: MENU_WIDTH, popoverHeight: MENU_HEIGHT, viewport: A03S_VIEWPORT, align: 'end',
    });
    expect(placement.side).toBe('above');
    expect(placement.top + MENU_HEIGHT).toBe(anchor.top - GAP);
    expect(placement.maxHeight).toBe(anchor.top - GAP * 2);
  });

  it('clamps to the viewport edges horizontally', () => {
    const startAligned = computeAnchoredPopoverPosition({
      anchor: triggerAt(100, 330), popoverWidth: MENU_WIDTH, popoverHeight: MENU_HEIGHT, viewport: A03S_VIEWPORT, align: 'start',
    });
    expect(startAligned.left).toBe(A03S_VIEWPORT.width - MENU_WIDTH - GAP);
    const endAligned = computeAnchoredPopoverPosition({
      anchor: triggerAt(100, 4), popoverWidth: MENU_WIDTH, popoverHeight: MENU_HEIGHT, viewport: A03S_VIEWPORT, align: 'end',
    });
    expect(endAligned.left).toBe(GAP);
  });

  it('measures room against the visible area above the soft keyboard', () => {
    const keyboardShrunk = { width: 384, height: 320, offsetTop: 0 };
    const placement = computeAnchoredPopoverPosition({
      anchor: triggerAt(260, 300), popoverWidth: MENU_WIDTH, popoverHeight: MENU_HEIGHT, viewport: keyboardShrunk, align: 'end',
    });
    expect(placement.side).toBe('above');
    expect(placement.top).toBeGreaterThanOrEqual(GAP);
  });

  it('keeps a usable height in a cramped viewport', () => {
    const placement = computeAnchoredPopoverPosition({
      anchor: triggerAt(20, 300), popoverWidth: MENU_WIDTH, popoverHeight: MENU_HEIGHT,
      viewport: { width: 384, height: 90, offsetTop: 0 }, align: 'end',
    });
    expect(placement.maxHeight).toBe(ANCHORED_POPOVER_CONFIG.minimumMaxHeightPixels);
  });
});
