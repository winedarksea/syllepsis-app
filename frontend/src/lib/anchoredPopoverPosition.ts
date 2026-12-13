// Where a menu anchored to a trigger goes so it stays inside the visible viewport: below the
// trigger when there is room, flipped above when there is more room there, clamped horizontally,
// and height-capped to the side it opens on. Pure so the geometry is testable without layout.

export const ANCHORED_POPOVER_CONFIG = {
  /** Space kept between the popover and the trigger, and between the popover and viewport edges. */
  viewportEdgeGapPixels: 8,
  /** Below this much room under the trigger (or less than the popover needs), consider flipping up. */
  minimumComfortableHeightBelowPixels: 220,
  /** Never squeeze the popover shorter than this, even in a cramped viewport. */
  minimumMaxHeightPixels: 80,
} as const;

export type AnchoredPopoverAlign = 'start' | 'end';

export interface AnchorRect {
  top: number;
  bottom: number;
  left: number;
  right: number;
}

export interface VisibleViewportBox {
  width: number;
  height: number;
  offsetTop: number;
}

export interface AnchoredPopoverPlacement {
  left: number;
  top: number;
  maxHeight: number;
  side: 'below' | 'above';
}

export function computeAnchoredPopoverPosition({
  anchor, popoverWidth, popoverHeight, viewport, align,
}: {
  anchor: AnchorRect;
  popoverWidth: number;
  /** Natural (unscrolled) content height. */
  popoverHeight: number;
  viewport: VisibleViewportBox;
  align: AnchoredPopoverAlign;
}): AnchoredPopoverPlacement {
  const gap = ANCHORED_POPOVER_CONFIG.viewportEdgeGapPixels;
  const preferredLeft = align === 'end' ? anchor.right - popoverWidth : anchor.left;
  const rightmostLeft = viewport.width - popoverWidth - gap;
  const left = Math.max(gap, Math.min(preferredLeft, rightmostLeft));

  const visibleBottom = viewport.offsetTop + viewport.height;
  const roomBelow = visibleBottom - anchor.bottom - gap * 2;
  const roomAbove = anchor.top - viewport.offsetTop - gap * 2;
  const belowIsCramped = roomBelow < Math.min(popoverHeight, ANCHORED_POPOVER_CONFIG.minimumComfortableHeightBelowPixels);
  const side = belowIsCramped && roomAbove > roomBelow ? 'above' : 'below';
  const maxHeight = Math.max(ANCHORED_POPOVER_CONFIG.minimumMaxHeightPixels, side === 'above' ? roomAbove : roomBelow);
  const renderedHeight = Math.min(popoverHeight, maxHeight);
  const top = side === 'above'
    ? Math.max(viewport.offsetTop + gap, anchor.top - gap - renderedHeight)
    : anchor.bottom + gap;
  return { left, top, maxHeight, side };
}
