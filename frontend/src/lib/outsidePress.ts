// Dismissing a popover on a press outside it. A mouse press dismisses on pointerdown, as desktop
// menus do. A touch or pen press dismisses only when it ends in pointerup: Android's edge Back
// gesture delivers pointerdown to the page first and then pointercancel once the system claims
// the swipe, so dismissing on pointerdown would close the popover *and* let that Back close the
// layer beneath it. A touch that turns into a scroll is cancelled the same way and dismisses
// nothing.

/** Pointer types the system may still claim for a gesture; any other press (mouse, or a synthetic
 * event with no type) dismisses at once. */
const DEFERRED_POINTER_TYPES: ReadonlySet<string> = new Set(['touch', 'pen']);

/** Calls `onOutsidePress` for each press whose target `isOutside` accepts. Returns the remover. */
export function listenForOutsidePress(
  isOutside: (target: Node) => boolean,
  onOutsidePress: () => void,
): () => void {
  const pendingTouchPointerIds = new Set<number>();

  function pressStarted(event: PointerEvent) {
    if (!(event.target instanceof Node) || !isOutside(event.target)) return;
    if (DEFERRED_POINTER_TYPES.has(event.pointerType)) pendingTouchPointerIds.add(event.pointerId);
    else onOutsidePress();
  }

  function pressEnded(event: PointerEvent) {
    if (pendingTouchPointerIds.delete(event.pointerId)) onOutsidePress();
  }

  function pressCancelled(event: PointerEvent) {
    pendingTouchPointerIds.delete(event.pointerId);
  }

  document.addEventListener('pointerdown', pressStarted);
  document.addEventListener('pointerup', pressEnded);
  document.addEventListener('pointercancel', pressCancelled);
  return () => {
    document.removeEventListener('pointerdown', pressStarted);
    document.removeEventListener('pointerup', pressEnded);
    document.removeEventListener('pointercancel', pressCancelled);
  };
}
