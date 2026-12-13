// Android system Back as one ordered stack. Tauri's AppPlugin sends Back to JS only while a
// `back-button` listener is registered; with none, the WebView goes back or the app leaves
// (the activity's default). Several listeners would all fire at once, so exactly one root
// subscription exists, and only while something here can consume the press: each press goes to
// the topmost layer alone. At the root (no layers) it is unregistered and Back leaves the app.

import { useEffect, useRef } from 'react';
import { onBackButtonPress } from '@tauri-apps/api/app';
import { isTauri, type PluginListener } from '@tauri-apps/api/core';

/** Higher tiers take Back first; within a tier the most recently activated layer wins. Overlays
 * (dialogs, menus, the drawer, selection mode) sit over the open note's page, which sits over
 * the per-session view history. Tiers keep a remounted editor from jumping above an open dialog. */
export const BACK_LAYER_TIERS = Object.freeze({ viewHistory: 0, page: 1, overlay: 2 });
export type BackLayerTier = keyof typeof BACK_LAYER_TIERS;

interface BackLayer {
  id: number;
  tier: BackLayerTier;
  /** A busy layer (saving, a job in flight) still consumes the press; it just does not close. */
  handleBack: () => void;
}

const ANDROID_USER_AGENT_PATTERN = /Android/i;

let nextBackLayerId = 1;
let backLayers: BackLayer[] = [];
let nativeListener: PluginListener | null = null;
let nativeListenerRequestPending = false;

function nativeBackIsRoutedToJs(): boolean {
  return isTauri() && ANDROID_USER_AGENT_PATTERN.test(navigator.userAgent);
}

const reportNativeListenerError = (error: unknown) => console.warn('Android Back listener:', error);

/** The layer the next press goes to, or null when nothing would consume it. */
function topmostBackLayer(): BackLayer | null {
  let topmost: BackLayer | null = null;
  for (const layer of backLayers) {
    if (!topmost || BACK_LAYER_TIERS[layer.tier] >= BACK_LAYER_TIERS[topmost.tier]) topmost = layer;
  }
  return topmost;
}

/** Runs one Back press: the topmost layer handles it. Returns false when no layer consumed it
 * (the native listener is then about to be removed, and the next press leaves the app). */
export function dispatchBackPress(): boolean {
  const layer = topmostBackLayer();
  if (!layer) return false;
  layer.handleBack();
  return true;
}

/** Registers or removes the single native listener to match whether any layer exists. The
 * register and unregister calls are async, so a change while one is pending is settled after it. */
function reconcileNativeListener(): void {
  if (!nativeBackIsRoutedToJs() || nativeListenerRequestPending) return;
  const wanted = backLayers.length > 0;
  if (wanted && !nativeListener) {
    nativeListenerRequestPending = true;
    // A failed registration is not retried in a loop: the next layer change tries again.
    Promise.resolve()
      .then(() => onBackButtonPress(() => { dispatchBackPress(); }))
      .then((listener) => {
        nativeListener = listener;
        nativeListenerRequestPending = false;
        reconcileNativeListener();
      }, (error: unknown) => {
        nativeListenerRequestPending = false;
        reportNativeListenerError(error);
      });
  } else if (!wanted && nativeListener) {
    const listener = nativeListener;
    nativeListener = null;
    void listener.unregister().catch(reportNativeListenerError);
  }
}

/** Adds a layer on top of its tier. Returns the remover; calling it twice is harmless. */
export function pushBackLayer(tier: BackLayerTier, handleBack: () => void): () => void {
  const layer: BackLayer = { id: nextBackLayerId++, tier, handleBack };
  backLayers = [...backLayers, layer];
  reconcileNativeListener();
  return () => {
    backLayers = backLayers.filter((candidate) => candidate.id !== layer.id);
    reconcileNativeListener();
  };
}

/** True while some layer would consume Back (the native listener is, or is being, registered). */
export function hasBackLayers(): boolean {
  return backLayers.length > 0;
}

/** Test-only: forget every layer and the native listener between tests. */
export function resetBackLayersForTests(): void {
  backLayers = [];
  nativeListener = null;
  nativeListenerRequestPending = false;
}

/** While `active`, Back calls `onBack` (read at press time, so an inline callback is fine) and
 * nothing beneath this layer. The layer's place in its tier is fixed when it becomes active. */
export function useBackLayer(active: boolean, onBack: () => void, tier: BackLayerTier = 'overlay'): void {
  const onBackRef = useRef(onBack);
  useEffect(() => {
    onBackRef.current = onBack;
  });
  useEffect(() => {
    if (!active) return undefined;
    return pushBackLayer(tier, () => onBackRef.current());
  }, [active, tier]);
}
