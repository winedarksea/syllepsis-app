// The Graph's edges: similarity lines (dashed), then book order, then the links written in the notes
// on top. With a selection, the edges that do not explain it are dimmed, so the ones that do can be
// followed.
//
// Memoized: the canvas renders on every frame of a pan or pinch, and edges (often thousands) only
// change with the analysis or the selection. Dimming is a stroke-opacity on each line: an
// opacity, on the group or on every line, makes the WebView blend separate layers on each frame.

import { memo } from 'react';
import type { GraphLinkEdge, GraphPriorEdge, GraphSemanticEdge } from '../../types';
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
/** Dashes cost the WebView far more to draw than plain lines. Past this many similarity edges, only
 * those that explain the selection are dashed; the rest are faint enough to read as texture. */
const DASHED_SEMANTIC_EDGE_LIMIT = 400;
const LINK_EDGE_OPACITY = 0.72;
const UNRELATED_LINK_EDGE_OPACITY = 0.16;
/** Past this many links, lines that do not explain a selection fade in proportion to their number:
 * at full strength a densely linked book's map is one solid patch that hides its notes. */
const FULL_STRENGTH_LINK_EDGE_LIMIT = 150;

interface GraphEdgesProps {
  semanticEdges: readonly GraphSemanticEdge[];
  priorEdges: readonly GraphPriorEdge[];
  linkEdges: readonly GraphLinkEdge[];
  pointsById: ReadonlyMap<string, GraphPoint>;
  selectedNodeId: string | null;
  selectedClusterMemberIds: ReadonlySet<string>;
  /** The theme draws book-order edges as if woven over each other. */
  woven: boolean;
}

export const GraphEdges = memo(function GraphEdges({
  semanticEdges, priorEdges, linkEdges, pointsById, selectedNodeId, selectedClusterMemberIds, woven,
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
  const linkCrowdingFactor = Math.min(1, FULL_STRENGTH_LINK_EDGE_LIMIT / Math.max(1, linkEdges.length));
  const linkOpacity = (edge: GraphLinkEdge) => {
    if (!somethingSelected) return LINK_EDGE_OPACITY * linkCrowdingFactor;
    return explainsSelection(edge) ? LINK_EDGE_OPACITY : UNRELATED_LINK_EDGE_OPACITY * linkCrowdingFactor;
  };
  const dashAllSemanticEdges = semanticEdges.length <= DASHED_SEMANTIC_EDGE_LIMIT;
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
            className={dashAllSemanticEdges || (somethingSelected && explainsSelection(edge)) ? 'gv-semantic-edge--dashed' : undefined}
            style={{ strokeOpacity: semanticOpacity(edge) }}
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
    {linkEdges.length > 0 && (
      <g className="gv-link-edges">
        {linkEdges.map((edge) => {
          const source = pointsById.get(edge.source);
          const target = pointsById.get(edge.target);
          if (!source || !target) return null;
          return (
            <line
              key={`${edge.source}:${edge.target}`}
              x1={source.x} y1={source.y} x2={target.x} y2={target.y}
              className="gv-link-edge"
              style={{ strokeOpacity: linkOpacity(edge) }}
            />
          );
        })}
      </g>
    )}
  </>;
});
