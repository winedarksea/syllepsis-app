// The Graph's few edges drawn as SVG: book order, then the links written in the notes on top. The
// similarity lines, often thousands, are on a canvas underneath (GraphSimilarityCanvas). With a
// selection, the edges that do not explain it are dimmed, so the ones that do can be followed.
//
// Memoized: the edges only change with the analysis or the selection. Dimming is a stroke-opacity
// on each line: an opacity, on the group or on every line, makes the WebView blend separate layers
// on each frame.

import { memo } from 'react';
import type { GraphLinkEdge, GraphPriorEdge } from '../../types';
import type { GraphPoint } from '../graphGeometry';
import { edgeExplainsSelection } from './graphEdgeRelevance';

/** More book-order edges than this are drawn without the woven theme's casing. */
const WEAVE_LIMIT = 140;
const LINK_EDGE_OPACITY = 0.72;
const UNRELATED_LINK_EDGE_OPACITY = 0.16;
/** Past this many links, lines that do not explain a selection fade in proportion to their number:
 * at full strength a densely linked book's map is one solid patch that hides its notes. */
const FULL_STRENGTH_LINK_EDGE_LIMIT = 150;

interface GraphEdgesProps {
  priorEdges: readonly GraphPriorEdge[];
  linkEdges: readonly GraphLinkEdge[];
  pointsById: ReadonlyMap<string, GraphPoint>;
  selectedNodeId: string | null;
  selectedClusterMemberIds: ReadonlySet<string>;
  /** The theme draws book-order edges as if woven over each other. */
  woven: boolean;
}

export const GraphEdges = memo(function GraphEdges({
  priorEdges, linkEdges, pointsById, selectedNodeId, selectedClusterMemberIds, woven,
}: GraphEdgesProps) {
  const somethingSelected = selectedNodeId !== null || selectedClusterMemberIds.size > 0;
  const explainsSelection = (edge: { source: string; target: string }) => (
    edgeExplainsSelection(edge, selectedNodeId, selectedClusterMemberIds)
  );
  const linkCrowdingFactor = Math.min(1, FULL_STRENGTH_LINK_EDGE_LIMIT / Math.max(1, linkEdges.length));
  const linkOpacity = (edge: GraphLinkEdge) => {
    if (!somethingSelected) return LINK_EDGE_OPACITY * linkCrowdingFactor;
    return explainsSelection(edge) ? LINK_EDGE_OPACITY : UNRELATED_LINK_EDGE_OPACITY * linkCrowdingFactor;
  };
  const showCasing = woven && priorEdges.length <= WEAVE_LIMIT;
  return <>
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
