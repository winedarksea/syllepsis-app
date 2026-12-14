import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import type { PointerEvent as ReactPointerEvent, WheelEvent as ReactWheelEvent } from 'react';
import { Icon } from '../components/Icon';
import { useThemeStyle } from '../components/useThemeIcons';
import type {
  GraphAnalysisResult, GraphSemanticEdge,
} from '../types';
import {
  GRAPH_HEIGHT, GRAPH_WIDTH, graphNodePoint, paddedHullPath, zoomCameraAtPoint,
  type GraphCamera, type GraphPoint,
} from './graphGeometry';
import {
  findNearestActivatablePoint, SvgActivationTracker, svgUserPointToClient,
} from './graphInteraction';
import {
  clientDeltaToSvgUser, clientPointToSvgUser, midpointOf, WHEEL_ZOOM_SENSITIVITY, type SvgViewBox,
} from './graphPointerMath';
import { graphNodeTitle, groupNodesByCluster } from './graph/graphSelection';
import { INITIAL_GRAPH_CAMERA } from './graph/graphViewMemory';
import { useGraphMarkScale } from './graph/useGraphMarkScale';
import './GraphCanvas.css';

const WEAVE_LIMIT = 140;

export interface GraphCanvasSelection {
  nodeId: string | null;
  clusterId: number | null;
  /** Ids of the selected cluster's members, highlighted. Only the selected note is labelled:
   * cluster members sit close together, so their labels would pile on each other, and the
   * panel's member list is the readable view of them. */
  clusterMemberIds: ReadonlySet<string>;
}

const NO_CANVAS_SELECTION: GraphCanvasSelection = { nodeId: null, clusterId: null, clusterMemberIds: new Set() };

interface GraphCanvasProps {
  result: GraphAnalysisResult;
  semanticEdges: GraphSemanticEdge[];
  showAllTitles: boolean;
  showPriorRelationships?: boolean;
  loading: boolean;
  /** A click or tap selects; opening is an explicit button in the cluster panel, so exploring the
   * map never throws the writer into the editor. Null clears the selection (a tap on empty map). */
  onSelectNode: (id: string | null) => void;
  selection?: GraphCanvasSelection;
  /** Where the camera starts (the view remembered for this book). */
  initialCamera?: GraphCamera;
  onCameraChange?: (camera: GraphCamera) => void;
}

export function GraphCanvas({
  result,
  semanticEdges,
  showAllTitles,
  showPriorRelationships = true,
  loading,
  onSelectNode,
  selection = NO_CANVAS_SELECTION,
  initialCamera = INITIAL_GRAPH_CAMERA,
  onCameraChange,
}: GraphCanvasProps) {
  const themeStyle = useThemeStyle();
  const svgRef = useRef<SVGSVGElement>(null);
  const activePointers = useRef(new Map<number, GraphPoint>());
  const dragState = useRef<{ pointerId: number; x: number; y: number } | null>(null);
  const pinchState = useRef<{ distance: number } | null>(null);
  const activationTracker = useRef(new SvgActivationTracker());
  const [camera, setCamera] = useState(initialCamera);
  const [hoveredNodeId, setHoveredNodeId] = useState<string | null>(null);
  const markScale = useGraphMarkScale(svgRef, camera.zoom);
  // Read through a ref so a parent's inline callback does not re-fire on every render.
  const onCameraChangeRef = useRef(onCameraChange);
  useEffect(() => {
    onCameraChangeRef.current = onCameraChange;
  });
  useEffect(() => {
    onCameraChangeRef.current?.(camera);
  }, [camera]);

  const pointsById = useMemo(
    () => new Map(result.nodes.map((node) => [node.id, graphNodePoint(node)])),
    [result.nodes],
  );
  const nodesByCluster = useMemo(() => groupNodesByCluster(result.nodes), [result.nodes]);

  // The viewBox is the camera, so SVG user units are graph units for the rendered camera.
  const renderedViewBox: SvgViewBox = {
    x: camera.x, y: camera.y, width: GRAPH_WIDTH / camera.zoom, height: GRAPH_HEIGHT / camera.zoom,
  };

  const clientToGraph = (client: GraphPoint): GraphPoint => {
    const svg = svgRef.current;
    if (!svg) return { x: camera.x, y: camera.y };
    return clientPointToSvgUser(svg, client, renderedViewBox);
  };

  const handleWheel = (event: ReactWheelEvent<SVGSVGElement>) => {
    event.preventDefault();
    const factor = Math.exp(-event.deltaY * WHEEL_ZOOM_SENSITIVITY);
    const point = clientToGraph({ x: event.clientX, y: event.clientY });
    setCamera((current) => zoomCameraAtPoint(current, point, current.zoom * factor));
  };

  const handlePointerDown = (event: ReactPointerEvent<SVGSVGElement>) => {
    event.currentTarget.setPointerCapture(event.pointerId);
    activePointers.current.set(event.pointerId, { x: event.clientX, y: event.clientY });
    activationTracker.current.pointerDown(event);
    if (activePointers.current.size === 1) {
      dragState.current = { pointerId: event.pointerId, x: event.clientX, y: event.clientY };
    } else if (activePointers.current.size === 2) {
      pinchState.current = { distance: pointerDistance([...activePointers.current.values()]) };
      dragState.current = null;
    }
  };

  const handlePointerMove = (event: ReactPointerEvent<SVGSVGElement>) => {
    if (!activePointers.current.has(event.pointerId)) return;
    activePointers.current.set(event.pointerId, { x: event.clientX, y: event.clientY });
    activationTracker.current.pointerMove(event);
    if (activePointers.current.size === 2) {
      const points = [...activePointers.current.values()];
      const distance = pointerDistance(points);
      const previousDistance = pinchState.current?.distance ?? distance;
      const graphMidpoint = clientToGraph(midpointOf(points[0], points[1]));
      setCamera((current) =>
        zoomCameraAtPoint(current, graphMidpoint, current.zoom * distance / previousDistance));
      pinchState.current = { distance };
      return;
    }
    const drag = dragState.current;
    const svg = svgRef.current;
    if (!drag || drag.pointerId !== event.pointerId || !svg) return;
    const delta = clientDeltaToSvgUser(
      svg, drag, { x: event.clientX, y: event.clientY }, renderedViewBox,
    );
    // The delta is in units of the rendered zoom; a zoom still queued in state rescales it.
    const renderedZoom = camera.zoom;
    setCamera((current) => ({
      ...current,
      x: current.x - delta.x * renderedZoom / current.zoom,
      y: current.y - delta.y * renderedZoom / current.zoom,
    }));
    dragState.current = { pointerId: event.pointerId, x: event.clientX, y: event.clientY };
  };

  const handlePointerEnd = (event: ReactPointerEvent<SVGSVGElement>) => {
    // A busy phone can coalesce a swipe's moves away entirely; the lift point is the last move.
    if (event.type === 'pointerup') handlePointerMove(event);
    const activationPoint = activationTracker.current.pointerUp(event);
    if (activationPoint) {
      onSelectNode(findNearestGraphNode(event.clientX, event.clientY));
    }
    activePointers.current.delete(event.pointerId);
    if (activePointers.current.size < 2) pinchState.current = null;
    if (activePointers.current.size === 1) {
      const [pointerId, point] = [...activePointers.current.entries()][0];
      dragState.current = { pointerId, x: point.x, y: point.y };
    } else if (activePointers.current.size === 0) {
      dragState.current = null;
    }
  };

  const handlePointerCancel = (event: ReactPointerEvent<SVGSVGElement>) => {
    activationTracker.current.pointerCancel(event.pointerId);
    handlePointerEnd(event);
  };

  const zoomBy = (factor: number) => {
    const center = {
      x: camera.x + GRAPH_WIDTH / camera.zoom / 2,
      y: camera.y + GRAPH_HEIGHT / camera.zoom / 2,
    };
    setCamera((current) => zoomCameraAtPoint(current, center, current.zoom * factor));
  };

  const findNearestGraphNode = (clientX: number, clientY: number): string | null => {
    const svg = svgRef.current;
    const rect = svg?.getBoundingClientRect();
    if (!svg || !rect) return null;
    const visibleWidth = GRAPH_WIDTH / camera.zoom;
    const visibleHeight = GRAPH_HEIGHT / camera.zoom;
    const screenPoint = { x: clientX, y: clientY };
    const points = result.nodes.map((node) => {
      const point = pointsById.get(node.id)!;
      const clientPoint = svgUserPointToClient(svg, point.x, point.y);
      if (clientPoint) return { id: node.id, ...clientPoint };
      return {
        id: node.id,
        x: rect.left + (point.x - camera.x) / visibleWidth * rect.width,
        y: rect.top + (point.y - camera.y) / visibleHeight * rect.height,
      };
    });
    return findNearestActivatablePoint(points, screenPoint);
  };

  return (
    <div className={`gv-canvas${loading ? ' loading' : ''}`}>
      <svg
        ref={svgRef}
        viewBox={`${camera.x} ${camera.y} ${GRAPH_WIDTH / camera.zoom} ${GRAPH_HEIGHT / camera.zoom}`}
        className="gv-svg"
        style={{ '--gv-mark-scale': markScale } as CSSProperties}
        onWheel={handleWheel}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerEnd}
        onPointerCancel={handlePointerCancel}
      >
        <g className="gv-cluster-regions">
          {result.clusters.map((cluster) => {
            const members = nodesByCluster.get(cluster.id) ?? [];
            const points = members.map(graphNodePoint);
            if (points.length === 0) return null;
            const labelPoint = regionLabelPoint(points);
            const selectedClass = selection.clusterId === cluster.id ? ' gv-cluster-region--selected' : '';
            const className = `gv-cluster-region gv-cluster-${cluster.id % 5} gv-pattern-${cluster.id % 3}${selectedClass}`;
            return (
              <g key={cluster.id} className={className}>
                {points.length === 1 ? (
                  <circle cx={points[0].x} cy={points[0].y} r={38} />
                ) : points.length === 2 ? (
                  <line x1={points[0].x} y1={points[0].y} x2={points[1].x} y2={points[1].y} />
                ) : (
                  <path d={paddedHullPath(points)} />
                )}
                <text x={labelPoint.x} y={labelPoint.y}>{cluster.label}</text>
              </g>
            );
          })}
        </g>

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
                style={{ opacity: 0.16 + edge.similarity * 0.52 }}
              />
            );
          })}
        </g>

        {showPriorRelationships && (
          <g className="gv-prior-edges">
            {result.prior_edges.map((edge) => {
              const source = pointsById.get(edge.source);
              const target = pointsById.get(edge.target);
              if (!source || !target) return null;
              const showCasing = themeStyle.graphEdge === 'weave'
                && result.prior_edges.length <= WEAVE_LIMIT;
              return (
                <g key={`${edge.source}:${edge.target}`}>
                  {showCasing && <line x1={source.x} y1={source.y} x2={target.x} y2={target.y} className="gv-edge-casing" />}
                  <line x1={source.x} y1={source.y} x2={target.x} y2={target.y} className="gv-prior-edge" />
                </g>
              );
            })}
          </g>
        )}

        <g className="gv-nodes">
          {result.nodes.map((node) => {
            const point = pointsById.get(node.id)!;
            const selected = selection.nodeId === node.id;
            const active = hoveredNodeId === node.id || selected;
            const inSelectedCluster = selection.clusterMemberIds.has(node.id);
            const labelled = showAllTitles || active;
            const clusterClass = node.cluster_id == null ? '' : ` gv-node--${node.cluster_id % 5}`;
            const stateClasses = `${active ? ' gv-node-active' : ''}${selected ? ' gv-node-selected' : ''}${inSelectedCluster ? ' gv-node-in-selection' : ''}`;
            return (
              <g
                key={node.id}
                transform={`translate(${point.x} ${point.y}) scale(${markScale})`}
                className={`gv-node${clusterClass}${stateClasses}${node.outlier ? ' gv-node-outlier' : ''}${node.no_semantic_signal ? ' gv-node-no-signal' : ''}`}
                onMouseEnter={() => setHoveredNodeId(node.id)}
                onMouseLeave={() => setHoveredNodeId((current) => current === node.id ? null : current)}
              >
                <NodeShape graphNode={themeStyle.graphNode} active={active} />
                {node.outlier && <circle r={12} className="gv-node-status-ring" />}
                {node.no_semantic_signal && <circle r={11} className="gv-node-status-ring" />}
                {labelled && <text x={13} y={4} className="gv-node-label">{graphNodeTitle(node)}</text>}
              </g>
            );
          })}
        </g>
      </svg>

      <div className="gv-camera-controls" aria-label="Graph zoom controls">
        <button type="button" title="Zoom in" aria-label="Zoom in" onClick={() => zoomBy(1.3)}><Icon name="add" size={18} /></button>
        <button type="button" title="Zoom out" aria-label="Zoom out" onClick={() => zoomBy(1 / 1.3)}><Icon name="remove" size={18} /></button>
        <button type="button" title="Fit graph" aria-label="Fit graph" onClick={() => setCamera(INITIAL_GRAPH_CAMERA)}><Icon name="fit_screen" size={18} /></button>
      </div>

      <div className="gv-legend">
        <span><i className="gv-legend-line semantic" />Semantic similarity</span>
        {showPriorRelationships && <span><i className="gv-legend-line prior" />Prior relationship</span>}
        <span><i className="gv-legend-region" />Cluster</span>
        <span><i className="gv-legend-node outlier" />Outlier</span>
        <span><i className="gv-legend-node no-signal" />No semantic signal</span>
      </div>
      {loading && <div className="gv-loading-indicator">Reweaving graph…</div>}
    </div>
  );
}

function NodeShape({ graphNode, active }: { graphNode: string; active: boolean }) {
  const radius = active ? 8 : 6;
  if (graphNode === 'star') {
    const inset = radius * 0.42;
    const path = `M0,${-radius} L${inset},${-inset} L${radius},0 L${inset},${inset} L0,${radius} L${-inset},${inset} L${-radius},0 L${-inset},${-inset} Z`;
    return <path d={path} className="gv-node-dot" />;
  }
  if (graphNode === 'hex') {
    const points = Array.from({ length: 6 }, (_, index) => {
      const angle = Math.PI / 3 * index;
      return `${(radius * Math.cos(angle)).toFixed(2)},${(radius * Math.sin(angle)).toFixed(2)}`;
    }).join(' ');
    return <polygon points={points} className="gv-node-dot" />;
  }
  return <circle r={radius} className="gv-node-dot" />;
}

function pointerDistance(points: GraphPoint[]): number {
  return Math.hypot(points[0].x - points[1].x, points[0].y - points[1].y);
}

function regionLabelPoint(points: GraphPoint[]): GraphPoint {
  return {
    x: points.reduce((sum, point) => sum + point.x, 0) / points.length,
    y: Math.min(...points.map((point) => point.y)) - 34,
  };
}
