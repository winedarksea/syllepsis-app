// The part of the page the user can actually see. Android's soft keyboard shrinks and pans the
// visual viewport without resizing layout, so fixed overlays (dialogs, sheets, menus, the compact
// editor) size against this instead of 100dvh. One shared listener feeds every subscriber and
// mirrors the numbers into CSS variables on <html> while anything is subscribed.

import { useSyncExternalStore } from 'react';

export const VISUAL_VIEWPORT_CONFIG = {
  /** A shrink at least this large is the soft keyboard; smaller ones are system bars or rounding. */
  keyboardOpenThresholdPixels: 120,
  /** visualViewport.height and innerHeight disagree by sub-pixel rounding even with nothing open. */
  shrinkTolerancePixels: 1,
} as const;


export interface VisualViewportMetrics {
  /** Visible height in CSS pixels; the layout height while nothing shrinks it. */
  height: number;
  /** How far the visible area is panned down from the layout viewport's top. */
  offsetTop: number;
  layoutHeight: number;
  /** Visible area is shorter than layout at 1x zoom (keyboard or a system bar). */
  shrunk: boolean;
  keyboardOpen: boolean;
}

interface VisualViewportLike {
  height: number;
  offsetTop: number;
  scale: number;
}

export function measureVisualViewport(
  viewport: VisualViewportLike | null | undefined,
  layoutHeight: number,
): VisualViewportMetrics {
  // Pinch zoom also shrinks the visual viewport; only an unzoomed shrink means the keyboard.
  const shrunk = !!viewport && viewport.scale === 1
    && viewport.height < layoutHeight - VISUAL_VIEWPORT_CONFIG.shrinkTolerancePixels;
  if (!viewport || !shrunk) {
    return { height: layoutHeight, offsetTop: 0, layoutHeight, shrunk: false, keyboardOpen: false };
  }
  return {
    height: viewport.height,
    offsetTop: viewport.offsetTop,
    layoutHeight,
    shrunk: true,
    keyboardOpen: layoutHeight - viewport.height >= VISUAL_VIEWPORT_CONFIG.keyboardOpenThresholdPixels,
  };
}

function sameMetrics(first: VisualViewportMetrics, second: VisualViewportMetrics) {
  return first.height === second.height && first.offsetTop === second.offsetTop
    && first.layoutHeight === second.layoutHeight && first.keyboardOpen === second.keyboardOpen;
}

type VisualViewportListener = (metrics: VisualViewportMetrics) => void;

const listeners = new Set<VisualViewportListener>();
let currentMetrics: VisualViewportMetrics = measureVisualViewport(null, 0);
let detachViewportEvents: (() => void) | null = null;

function readCurrentMetrics() {
  return measureVisualViewport(window.visualViewport, window.innerHeight);
}

// Literal names (not constants) so tests/undefined-css-vars.test.ts sees them declared.
function writeCssVariables(metrics: VisualViewportMetrics) {
  const rootStyle = document.documentElement.style;
  rootStyle.setProperty('--visual-viewport-height', `${metrics.height}px`);
  rootStyle.setProperty('--visual-viewport-offset-top', `${metrics.offsetTop}px`);
}

function clearCssVariables() {
  const rootStyle = document.documentElement.style;
  rootStyle.removeProperty('--visual-viewport-height');
  rootStyle.removeProperty('--visual-viewport-offset-top');
}

function refreshMetrics() {
  const next = readCurrentMetrics();
  if (sameMetrics(next, currentMetrics)) return;
  currentMetrics = next;
  writeCssVariables(next);
  for (const listener of Array.from(listeners)) listener(next);
}

function attachViewportEvents() {
  const viewport = window.visualViewport;
  viewport?.addEventListener('resize', refreshMetrics);
  viewport?.addEventListener('scroll', refreshMetrics);
  window.addEventListener('resize', refreshMetrics);
  return () => {
    viewport?.removeEventListener('resize', refreshMetrics);
    viewport?.removeEventListener('scroll', refreshMetrics);
    window.removeEventListener('resize', refreshMetrics);
  };
}

/** Calls `listener` whenever the visible area changes; returns the unsubscribe. */
export function subscribeToVisualViewport(listener: VisualViewportListener): () => void {
  if (listeners.size === 0) {
    currentMetrics = readCurrentMetrics();
    writeCssVariables(currentMetrics);
    detachViewportEvents = attachViewportEvents();
  }
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
    if (listeners.size > 0) return;
    detachViewportEvents?.();
    detachViewportEvents = null;
    clearCssVariables();
  };
}

/** Latest metrics. Stable between changes, as useSyncExternalStore requires. */
export function getVisualViewportSnapshot(): VisualViewportMetrics {
  if (listeners.size === 0) {
    const fresh = readCurrentMetrics();
    if (!sameMetrics(fresh, currentMetrics)) currentMetrics = fresh;
  }
  return currentMetrics;
}

/** Re-renders on keyboard open/close and visible-area changes; keeps the CSS variables live. */
export function useVisualViewport(): VisualViewportMetrics {
  return useSyncExternalStore(subscribeToVisualViewport, getVisualViewportSnapshot);
}
