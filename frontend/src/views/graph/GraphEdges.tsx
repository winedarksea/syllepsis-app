// The Graph's edges: similarity lines, then the book-order lines over them. With a selection, the
// edges that do not explain it are dimmed, so the ones that do can be followed.
//
// Memoized: the canvas renders on every frame of a pan or pinch, and edges (often thousands) only
// change with the analysis or the selection. Dimming is an opacity on each line rather than on a
// group, which would make the WebView composite a map-sized layer while panning.

import { memo } from 'react';
import type { GraphPriorEdge, GraphSemanticEdge } from '../../types';
import type { GraphPoint } from '../graphGeometry';
import { edgeExplainsSelection } from './graphEdgeRelevance';

/** Similarity edges stay quiet: the clusters and titles carry the map, edges hint at texture. */
const SEMANTIC_EDGE_BASE_OPACITY = 0.1;
const SEMANTIC_EDGE_SIMILARITY_OPACITY = 0.32;
/** With a selection: its edges come forward, the rest stay only as texture. */
const SELECTED_SEMANTIC_EDGE_OPACITY_FACTOR = 2;
const UNRELATED_SEMANTIC_EDGE_OPACITY_FACTOR = 0.25;
/** More book-order edges than this are drawn without the woven theme's casing. */
const WEAVE_LIMIT = 140;

interface GraphEdgesProps {
  semanticEdges: readonly GraphSemanticEdge[];
  priorEdges: readonly GraphPriorEdge[];
  pointsById: ReadonlyMap<string, GraphPoint>;
  selectedNodeId: string | null;
  selectedClusterMemberIds: ReadonlySet<string>;
  /** The theme draws book-order edges as if woven over each other. */
  woven: boolean;
}

export const GraphEdges = memo(function GraphEdges({
  semanticEdges, priorEdges, pointsById, selectedNodeId, selectedClusterMemberIds, woven,
}: GraphEdgesProps) {
  const somethingSelected = selectedNodeId !== null || selectedClusterMemberIds.size > 0;
  const explainsSelection = (edge: { source: string; target: string }) => (
    edgeExplainsSelection(edge, selectedNodeId, selectedClusterMemberIds)
  );
  const semanticOpacity = (edge: GraphSemanticEdge) => {
    const opacity = SEMANTIC_EDGE_BASE_OPACITY + edge.similarity * SEMANTIC_EDGE_SIMILARITY_OPACITY;
    if (!somethingSelected) return opacity;
    return opacity * (explainsSelection(edge) ? SELECTED_SEMANTIC_EDGE_OPACITY_FACTOR : UNRELATED_SEMANTIC_EDGE_OPACITY_FACTOR);
  };
  const showCasing = woven && priorEdges.length <= WEAVE_LIMIT;
  return <>
    <g className="gv-semantic-edges">
      {semanticEdges.map((edge) => {
        const source = pointsById.get(edge.source);
        const target = pointsById.get(edge.target);
        if (!source || !target) return null;
        return (
          <line
            key={`${edge.source}:${edge.target}`}
            x1={source.x}
            y1={source.y}
            x2={target.x}
            y2={target.y}
            style={{ opacity: semanticOpacity(edge) }}
          />
        );
      })}
    </g>
    {priorEdges.length > 0 && (
      <g className="gv-prior-edges">
        {priorEdges.map((edge) => {
          const source = pointsById.get(edge.source);
          const target = pointsById.get(edge.target);
          if (!source || !target) return null;
          const dimmed = somethingSelected && !explainsSelection(edge);
          return (
            <g key={`${edge.source}:${edge.target}`}>
              {/* No casing on a dimmed line: it would cut opaque gaps into the lines that matter. */}
              {showCasing && !dimmed && <line x1={source.x} y1={source.y} x2={target.x} y2={target.y} className="gv-edge-casing" />}
              <line
                x1={source.x} y1={source.y} x2={target.x} y2={target.y}
                className={dimmed ? 'gv-prior-edge gv-prior-edge--dimmed' : 'gv-prior-edge'}
              />
            </g>
          );
        })}
      </g>
    )}
  </>;
});
