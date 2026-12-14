// Title sizes for graph label placement. Hidden probe <text> elements carry the real label classes,
// so their computed font follows the theme; a canvas measures each title in that font, and the
// probe's rendered length calibrates the canvas (Android's text zoom can scale rendered SVG text
// without the computed font-size showing it). Without a layout engine (jsdom) widths are estimated.

import { useLayoutEffect, useState, type RefObject } from 'react';
import type { GraphLabelFont } from './graphLabelPlacement';

export const GRAPH_LABEL_LINE_HEIGHT_EM = 1.25;
/** Average advance of a sans title character, used only where nothing can measure text. */
const ESTIMATED_CHARACTER_WIDTH_EM = 0.56;
/** Fallback size when a probe has no computed font-size (matches .gv-node-label). */
const FALLBACK_FONT_SIZE_PX = 13;
export const GRAPH_LABEL_CALIBRATION_TEXT = 'Sourdough starter wave table';

export interface GraphLabelMetrics {
  /** Width of one line, label-local units. */
  measureText(text: string, font: GraphLabelFont): number;
  lineHeight(font: GraphLabelFont): number;
}

export type GraphLabelProbes = Record<GraphLabelFont, SVGTextElement | null>;

interface ResolvedFont {
  canvasFont: string;
  sizePx: number;
  /** Rendered length ÷ canvas length for the same text. */
  calibration: number;
}

type MeasuringContext = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

function measuringContext(): MeasuringContext | null {
  if (typeof OffscreenCanvas !== 'undefined') return new OffscreenCanvas(1, 1).getContext('2d');
  return document.createElement('canvas').getContext('2d');
}

function canRenderText(probe: SVGTextElement | null): probe is SVGTextElement {
  return probe !== null && typeof probe.getComputedTextLength === 'function';
}

function resolveFont(probe: SVGTextElement | null, context: MeasuringContext | null): ResolvedFont {
  const style = probe ? getComputedStyle(probe) : null;
  const sizePx = Number.parseFloat(style?.fontSize ?? '') || FALLBACK_FONT_SIZE_PX;
  const canvasFont = style
    ? `${style.fontStyle} ${style.fontWeight} ${sizePx}px ${style.fontFamily}`
    : `${sizePx}px sans-serif`;
  if (!context || !canRenderText(probe)) return { canvasFont, sizePx, calibration: 1 };
  context.font = canvasFont;
  const canvasLength = context.measureText(GRAPH_LABEL_CALIBRATION_TEXT).width;
  const renderedLength = probe.getComputedTextLength();
  const calibration = canvasLength > 0 && renderedLength > 0 ? renderedLength / canvasLength : 1;
  return { canvasFont, sizePx, calibration };
}

export function createGraphLabelMetrics(probes: GraphLabelProbes): GraphLabelMetrics {
  const layoutAvailable = Object.values(probes).every(canRenderText);
  const context = layoutAvailable ? measuringContext() : null;
  const fonts = {
    note: resolveFont(probes.note, context),
    'note-strong': resolveFont(probes['note-strong'], context),
    cluster: resolveFont(probes.cluster, context),
  } satisfies Record<GraphLabelFont, ResolvedFont>;
  const widths = new Map<string, number>();
  return {
    measureText(text, font) {
      const key = `${font}\u0000${text}`;
      const cached = widths.get(key);
      if (cached !== undefined) return cached;
      const resolved = fonts[font];
      let width: number;
      if (context) {
        context.font = resolved.canvasFont;
        width = context.measureText(text).width * resolved.calibration;
      } else {
        width = text.length * resolved.sizePx * ESTIMATED_CHARACTER_WIDTH_EM;
      }
      widths.set(key, width);
      return width;
    },
    lineHeight(font) {
      const resolved = fonts[font];
      return resolved.sizePx * resolved.calibration * GRAPH_LABEL_LINE_HEIGHT_EM;
    },
  };
}

/**
 * Metrics for the probes in `probesRef`, rebuilt when `fontKey` changes (theme switch) and once
 * the web fonts finish loading (titles measured in a fallback font would be placed too tight).
 */
export function useGraphLabelMetrics(probesRef: RefObject<GraphLabelProbes>, fontKey: unknown): GraphLabelMetrics | null {
  const [metrics, setMetrics] = useState<GraphLabelMetrics | null>(null);
  const [fontsLoadedRevision, setFontsLoadedRevision] = useState(0);
  useLayoutEffect(() => {
    let cancelled = false;
    void document.fonts?.ready.then(() => {
      if (!cancelled) setFontsLoadedRevision((revision) => revision + 1);
    });
    return () => {
      cancelled = true;
    };
  }, []);
  useLayoutEffect(() => {
    setMetrics(createGraphLabelMetrics(probesRef.current));
  }, [probesRef, fontKey, fontsLoadedRevision]);
  return metrics;
}
