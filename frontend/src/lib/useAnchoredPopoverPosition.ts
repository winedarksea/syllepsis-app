// Measures an open popover and pins it with position: fixed next to its trigger, so scroll
// containers with overflow: auto/hidden cannot clip it. Re-measures while open on scroll, resize
// and visual-viewport (soft keyboard) changes. The popover must be styled position: fixed.

import { useLayoutEffect, useState, type CSSProperties, type RefObject } from 'react';
import { computeAnchoredPopoverPosition, type AnchoredPopoverAlign } from './anchoredPopoverPosition';
import { getVisualViewportSnapshot, subscribeToVisualViewport } from './useVisualViewport';

// Not visibility: hidden: the first measurement lands before paint, and a hidden menu item could
// not take the focus the menu moves into it on open.
const UNMEASURED_POPOVER_STYLE: CSSProperties = { left: 0, top: 0 };

/** A transform, filter or containment on an ancestor makes it, not the viewport, the box that
 * position: fixed is relative to (the phone drawer slides with a transform). */
function establishesFixedContainingBlock(style: CSSStyleDeclaration) {
  const hasValue = (value: string | undefined) => !!value && value !== 'none';
  return hasValue(style.transform) || hasValue(style.perspective) || hasValue(style.filter)
    || hasValue(style.backdropFilter)
    || /paint|layout|strict|content/.test(style.contain ?? '')
    || /transform|perspective|filter/.test(style.willChange ?? '')
    || (!!style.containerType && style.containerType !== 'normal');
}

/** Viewport position of the box that position: fixed is measured from. The containing block is
 * the ancestor's padding box, so a border on that ancestor offsets it by clientLeft/clientTop. */
export function fixedContainingBlockOrigin(popover: HTMLElement) {
  for (let ancestor = popover.parentElement; ancestor && ancestor !== document.documentElement; ancestor = ancestor.parentElement) {
    if (establishesFixedContainingBlock(getComputedStyle(ancestor))) {
      const borderBox = ancestor.getBoundingClientRect();
      return { left: borderBox.left + ancestor.clientLeft, top: borderBox.top + ancestor.clientTop };
    }
  }
  return { left: 0, top: 0 };
}

export function useAnchoredPopoverPosition(
  open: boolean,
  anchorRef: RefObject<HTMLElement | null>,
  popoverRef: RefObject<HTMLElement | null>,
  { align, maximumHeightPixels = Number.POSITIVE_INFINITY }: { align: AnchoredPopoverAlign; maximumHeightPixels?: number },
): CSSProperties {
  const [popoverStyle, setPopoverStyle] = useState<CSSProperties>(UNMEASURED_POPOVER_STYLE);

  useLayoutEffect(() => {
    if (!open) return;
    const placePopover = () => {
      const anchor = anchorRef.current;
      const popover = popoverRef.current;
      if (!anchor || !popover) return;
      const visible = getVisualViewportSnapshot();
      const placement = computeAnchoredPopoverPosition({
        anchor: anchor.getBoundingClientRect(),
        popoverWidth: popover.offsetWidth,
        popoverHeight: Math.min(popover.scrollHeight, maximumHeightPixels),
        viewport: { width: document.documentElement.clientWidth, height: visible.height, offsetTop: visible.offsetTop },
        align,
      });
      const origin = fixedContainingBlockOrigin(popover);
      setPopoverStyle({
        left: placement.left - origin.left,
        top: placement.top - origin.top,
        maxHeight: Math.min(placement.maxHeight, maximumHeightPixels),
      });
    };
    const placePopoverUnlessScrollingItself = (event: Event) => {
      if (event.target instanceof Node && popoverRef.current?.contains(event.target)) return;
      placePopover();
    };
    placePopover();
    const unsubscribeFromViewport = subscribeToVisualViewport(placePopover);
    window.addEventListener('resize', placePopover);
    // Capture: any scrolling ancestor moves the trigger.
    window.addEventListener('scroll', placePopoverUnlessScrollingItself, true);
    return () => {
      setPopoverStyle(UNMEASURED_POPOVER_STYLE);
      unsubscribeFromViewport();
      window.removeEventListener('resize', placePopover);
      window.removeEventListener('scroll', placePopoverUnlessScrollingItself, true);
    };
  }, [open, anchorRef, popoverRef, align, maximumHeightPixels]);

  return popoverStyle;
}
