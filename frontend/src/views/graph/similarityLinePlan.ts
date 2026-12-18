// The Graph's similarity lines as a canvas drawing plan: every line's style (opacity, dashed) worked
// out once per analysis or selection, then grouped so the canvas sets its style a few dozen times
// a frame instead of once per line. A 1,570-note book draws about 15,000 of these lines; as SVG
// elements they made a pan redraw take up to 2 s on a low-end phone.

import type { GraphSemanticEdge } from '../../types';
import type { GraphPoint } from '../graphGeometry';
import { edgeExplainsSelection } from './graphEdgeRelevance';

export const SIMILARITY_LINE_STYLE = {
  /** Similarity lines stay quiet: the clusters and titles carry the map, lines hint at texture. */
  baseOpacity: 0.1,
  similarityOpacity: 0.32,
  /** With a selection: its lines come forward, the rest stay only as texture. */
  selectedOpacityFactor: 2,
  unrelatedOpacityFactor: 0.25,
  /** Dashes cost far more to draw than plain lines. Past this many lines, only those that explain
   * the selection are dashed; the rest are faint enough to read as texture. */
  dashedLineLimit: 400,
  /** Opacities are rounded to this step so lines share a batch; a 0.02 alpha step is not visible
   * on lines this faint, and keeps the batch count to a few dozen. */
  opacityBucketStep: 0.02,
} as const;

export interface SimilarityLineSelection {
  nodeId: string | null;
  clusterMemberIds: ReadonlySet<string>;
}

/** Lines drawn with one style. `segments` holds x1, y1, x2, y2 per line, in graph units. */
export interface SimilarityLineBatch {
  opacity: number;
  dashed: boolean;
  segments: Float32Array;
}

function bucketedOpacity(opacity: number): number {
  const step = SIMILARITY_LINE_STYLE.opacityBucketStep;
  const bucketed = Math.round(opacity / step) * step;
  // Never rounded away to nothing, and kept to the step's precision for a stable batch key.
  return Number(Math.min(1, Math.max(step, bucketed)).toFixed(4));
}

/** One similarity line's opacity before bucketing, with the selection's emphasis applied. */
export function similarityLineOpacity(similarity: number, somethingSelected: boolean, explainsSelection: boolean): number {
  const opacity = SIMILARITY_LINE_STYLE.baseOpacity + similarity * SIMILARITY_LINE_STYLE.similarityOpacity;
  if (!somethingSelected) return opacity;
  return opacity * (explainsSelection
    ? SIMILARITY_LINE_STYLE.selectedOpacityFactor
    : SIMILARITY_LINE_STYLE.unrelatedOpacityFactor);
}

/** Groups the lines by drawn style. Lines whose ends have no position are skipped. Batches come
 * plain before dashed and faint before strong, so the lines that explain a selection draw on top. */
export function planSimilarityLineBatches(
  edges: readonly GraphSemanticEdge[],
  pointsById: ReadonlyMap<string, GraphPoint>,
  selection: SimilarityLineSelection,
): SimilarityLineBatch[] {
  const somethingSelected = selection.nodeId !== null || selection.clusterMemberIds.size > 0;
  const dashEveryLine = edges.length <= SIMILARITY_LINE_STYLE.dashedLineLimit;
  const coordinatesByStyle = new Map<string, { opacity: number; dashed: boolean; coordinates: number[] }>();
  for (const edge of edges) {
    const source = pointsById.get(edge.source);
    const target = pointsById.get(edge.target);
    if (!source || !target) continue;
    const explains = somethingSelected && edgeExplainsSelection(edge, selection.nodeId, selection.clusterMemberIds);
    const opacity = bucketedOpacity(similarityLineOpacity(edge.similarity, somethingSelected, explains));
    const dashed = dashEveryLine || explains;
    const styleKey = `${dashed ? 'dashed' : 'plain'}:${opacity}`;
    let group = coordinatesByStyle.get(styleKey);
    if (!group) {
      group = { opacity, dashed, coordinates: [] };
      coordinatesByStyle.set(styleKey, group);
    }
    group.coordinates.push(source.x, source.y, target.x, target.y);
  }
  return [...coordinatesByStyle.values()]
    .map(({ opacity, dashed, coordinates }) => ({ opacity, dashed, segments: Float32Array.from(coordinates) }))
    .sort((first, second) => Number(first.dashed) - Number(second.dashed) || first.opacity - second.opacity);
}

/** A short, stable description of the plan ("0.06:plain:120 0.42:dashed:3"), exposed on the canvas
 * so end-to-end checks can read what was drawn. */
export function describeSimilarityLineBatches(batches: readonly SimilarityLineBatch[]): string {
  return batches
    .map((batch) => `${batch.opacity}:${batch.dashed ? 'dashed' : 'plain'}:${batch.segments.length / 4}`)
    .join(' ');
}
