// Scroll capture and restore for reading-trail stops. The editor has an outer scroller
// (.editor-content) and one per writing surface, and which one carries the reader's place depends
// on mode and layout, so every scroller that is scrolled is recorded and put back.

import type { ReadingTrailScrollOffsets } from '../lib/readingTrail';

/** Root of the one mounted editor; scrollers are looked up inside it. */
export const EDITOR_ROOT_SELECTOR = '.editor-container';

/** Every element in the editor that can hold the reader's place. */
export const EDITOR_SCROLLER_SELECTORS = [
  '.editor-content',
  '.editor-read-wrap',
  '.lexical-content-editable',
  '.editor-raw-textarea',
] as const;

/** How long a restore keeps waiting for the note's content to grow tall enough. Read mode renders
 * the markdown asynchronously, so the first frames after a load are often too short to scroll. */
export const READING_TRAIL_SCROLL_RESTORE_WINDOW_MS = 2000;

export function captureEditorScrollOffsets(root: ParentNode | null): ReadingTrailScrollOffsets {
  const offsets: Record<string, number> = {};
  if (!root) return offsets;
  for (const selector of EDITOR_SCROLLER_SELECTORS) {
    const scrollTop = root.querySelector(selector)?.scrollTop ?? 0;
    if (scrollTop > 0) offsets[selector] = scrollTop;
  }
  return offsets;
}

/** Applies each offset the scroller can already reach; returns the selectors still waiting. Once
 * `final` is set, offsets are applied anyway (the browser clamps them) so the reader lands as
 * close as the content allows. */
export function applyReachableScrollOffsets(
  root: ParentNode,
  pending: ReadingTrailScrollOffsets,
  final: boolean,
): ReadingTrailScrollOffsets {
  const stillWaiting: Record<string, number> = {};
  for (const [selector, offset] of Object.entries(pending)) {
    const scroller = root.querySelector<HTMLElement>(selector);
    const reachable = scroller !== null && scroller.scrollHeight - scroller.clientHeight >= offset;
    if (scroller && (reachable || final)) scroller.scrollTop = offset;
    else stillWaiting[selector] = offset;
  }
  return stillWaiting;
}

/** Restores `offsets` over the next frames, until each scroller is reached or the window ends.
 * Each scroller is set once, so a reader who starts scrolling is not pulled back. Returns cancel. */
export function restoreEditorScrollOffsets(offsets: ReadingTrailScrollOffsets): () => void {
  let pending = offsets;
  let frame: number | null = null;
  const deadline = performance.now() + READING_TRAIL_SCROLL_RESTORE_WINDOW_MS;
  const step = () => {
    frame = null;
    const root = document.querySelector(EDITOR_ROOT_SELECTOR);
    const final = performance.now() >= deadline;
    if (root) pending = applyReachableScrollOffsets(root, pending, final);
    if (!final && Object.keys(pending).length > 0) frame = requestAnimationFrame(step);
  };
  if (Object.keys(pending).length > 0) frame = requestAnimationFrame(step);
  return () => {
    if (frame !== null) cancelAnimationFrame(frame);
  };
}
