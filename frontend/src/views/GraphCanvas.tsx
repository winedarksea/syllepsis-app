import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import type { PointerEvent as ReactPointerEvent, WheelEvent as ReactWheelEvent } from 'react';
import { useThemeStyle } from '../components/useThemeIcons';
import type {
  GraphAnalysisResult, GraphPriorEdge, GraphSemanticEdge,
} from '../types';
import {
  GRAPH_HEIGHT, GRAPH_WIDTH, graphNodePoint, zoomCameraAtPoint,
  type GraphCamera, type GraphPoint,
} from './graphGeometry';
import {
  findNearestActivatablePoint, SvgActivationTracker, svgUserPointToClient,
} from './graphInteraction';
import {
  clientDeltaToSvgUser, clientPointToSvgUser, midpointOf, rebaseSvgUserPoint, WHEEL_ZOOM_SENSITIVITY,
  type SvgViewBox,
} from './graphPointerMath';
import { GraphCanvasTools } from './GraphCanvasTools';
import { GraphClusterLabels, GraphClusterRegions } from './graph/GraphClusterMarks';
import { GraphEdges } from './graph/GraphEdges';
import { graphNodeIdsNearSelection } from './graph/graphEdgeRelevance';
import { GraphNodeMarks } from './graph/GraphNodeMarks';
import { GraphSimilarityCanvas } from './graph/GraphSimilarityCanvas';
import { groupNodesByCluster } from './graph/graphSelection';
import { GRAPH_LABEL_CALIBRATION_TEXT, useGraphLabelMetrics, type GraphLabelProbes } from './graph/graphLabelMeasure';
import { graphMarkScale } from './graph/graphMarkScale';
import { GRAPH_CLUSTER_SINGLE_RADIUS } from './graph/graphMarks';
import { planSimilarityLineBatches } from './graph/similarityLinePlan';
import { useFrameCoalescedCamera, type GraphCameraUpdate } from './graph/useFrameCoalescedCamera';
import { useGraphCanvasSize } from './graph/useGraphCanvasSize';
import type { GraphTitleMode } from '../lib/store';
import { useGraphLabelLayout } from './graph/useGraphLabelLayout';
import { boundsOfPoints, fitCameraToGraphBounds } from './graph/graphViewport';
import { INITIAL_GRAPH_CAMERA } from './graph/graphViewMemory';
import './GraphCanvas.css';

const ZOOM_BUTTON_FACTOR = 1.3;
/** Screen px around the fitted notes and regions: room for the start of the outermost titles. */
const GRAPH_FIT_MARGIN_PX = 16;

const NO_PRIOR_EDGES: GraphPriorEdge[] = [];

export interface GraphCanvasSelection {
  nodeId: string | null;
  clusterId: number | null;
  /** Ids of the selected cluster's members, highlighted; their titles are placed first. */
  clusterMemberIds: ReadonlySet<string>;
}

const NO_CANVAS_SELECTION: GraphCanvasSelection = { nodeId: null, clusterId: null, clusterMemberIds: new Set() };

interface GraphCanvasProps {
  result: GraphAnalysisResult;
  semanticEdges: GraphSemanticEdge[];
  titleMode: GraphTitleMode;
  showPriorRelationships?: boolean;
  loading: boolean;
  /** A click or tap selects; opening is an explicit button in the cluster panel, so exploring the
   * map never throws the writer into the editor. Null clears the selection (a tap on empty map). */
  onSelectNode: (id: string | null) => void;
  selection?: GraphCanvasSelection;
  /** Where the camera starts (the view remembered for this book). Null fits the notes on screen. */
  initialCamera?: GraphCamera | null;
  onCameraChange?: (camera: GraphCamera) => void;
}

export function GraphCanvas({
  result,
  semanticEdges,
  titleMode,
  showPriorRelationships = true,
  loading,
  onSelectNode,
  selection = NO_CANVAS_SELECTION,
  initialCamera = null,
  onCameraChange,
}: GraphCanvasProps) {
  const themeStyle = useThemeStyle();
  const svgRef = useRef<SVGSVGElement>(null);
  const toolsRef = useRef<HTMLDivElement>(null);
  const labelProbes = useRef<GraphLabelProbes>({ note: null, 'note-strong': null, cluster: null });
  const activePointers = useRef(new Map<number, GraphPoint>());
  const dragState = useRef<{ pointerId: number; x: number; y: number } | null>(null);
  const pinchState = useRef<{ distance: number } | null>(null);
  const activationTracker = useRef(new SvgActivationTracker());
  const [camera, setCamera] = useState(initialCamera ?? INITIAL_GRAPH_CAMERA);
  // The camera titles were placed for, held while a drag runs (see useGraphLabelLayout).
  const [gestureCamera, setGestureCamera] = useState<GraphCamera | null>(null);
  const [hoveredNodeId, setHoveredNodeId] = useState<string | null>(null);
  const { size, insets } = useGraphCanvasSize(svgRef, toolsRef);
  const markScale = graphMarkScale(size, camera.zoom);
  const labelMetrics = useGraphLabelMetrics(labelProbes, themeStyle);
  // Read through a ref so a parent's inline callback does not re-fire on every render.
  const onCameraChangeRef = useRef(onCameraChange);
  useEffect(() => {
    onCameraChangeRef.current = onCameraChange;
  });

  const pointsById = useMemo(
    () => new Map(result.nodes.map((node) => [node.id, graphNodePoint(node)])),
    [result.nodes],
  );
  const nodesByCluster = useMemo(() => groupNodesByCluster(result.nodes), [result.nodes]);

  const fittedCamera = useCallback((): GraphCamera | null => {
    const nodeBounds = boundsOfPoints([...pointsById.values()]);
    if (!nodeBounds || !size || size.width <= 0 || size.height <= 0) return null;
    // Cluster regions reach past their outermost members (a lone member's disc furthest); frame them.
    const reach = GRAPH_CLUSTER_SINGLE_RADIUS;
    const bounds = {
      left: nodeBounds.left - reach, top: nodeBounds.top - reach,
      right: nodeBounds.right + reach, bottom: nodeBounds.bottom + reach,
    };
    return fitCameraToGraphBounds(bounds, size, insets, GRAPH_FIT_MARGIN_PX);
  }, [pointsById, size, insets]);

  // With nothing remembered, frame the notes above the tools once the canvas has a size, unless
  // the user has already moved the map. Only a framed or user-chosen view is remembered: an
  // unmeasured canvas's placeholder camera would stop the next visit from fitting.
  const cameraSettled = useRef(initialCamera !== null);
  const moveCamera = useCallback((next: GraphCamera | GraphCameraUpdate) => {
    cameraSettled.current = true;
    setCamera(next);
  }, []);
  const { queueCameraUpdate, flushCameraUpdates } = useFrameCoalescedCamera(moveCamera);
  useLayoutEffect(() => {
    if (cameraSettled.current) return;
    const fitted = fittedCamera();
    if (!fitted) return;
    cameraSettled.current = true;
    setCamera(fitted);
  }, [fittedCamera]);
  useEffect(() => {
    if (cameraSettled.current) onCameraChangeRef.current?.(camera);
  }, [camera]);

  const nearSelection = useMemo(
    () => graphNodeIdsNearSelection(selection, result.link_edges, semanticEdges),
    [selection, result.link_edges, semanticEdges],
  );
  const similarityLineBatches = useMemo(
    () => planSimilarityLineBatches(semanticEdges, pointsById, selection),
    [semanticEdges, pointsById, selection],
  );

  const labels = useGraphLabelLayout({
    nodes: result.nodes,
    clusters: result.clusters,
    pointsById,
    nodesByCluster,
    selectedNodeId: selection.nodeId,
    selectedClusterId: selection.clusterId,
    hoveredNodeId,
    titleMode,
    camera: gestureCamera ?? camera,
    markScale,
    size,
    insets,
    metrics: labelMetrics,
  });

  // The viewBox is the camera, so SVG user units are graph units for the rendered camera. A new
  // object only when the camera moved, so the similarity canvas redraws only then.
  const renderedViewBox = useMemo<SvgViewBox>(() => ({
    x: camera.x, y: camera.y, width: GRAPH_WIDTH / camera.zoom, height: GRAPH_HEIGHT / camera.zoom,
  }), [camera]);
  const viewBoxAttribute = `${renderedViewBox.x} ${renderedViewBox.y} ${renderedViewBox.width} ${renderedViewBox.height}`;
  const markScaleStyle = { '--gv-mark-scale': markScale } as CSSProperties;

  const clientToGraph = (client: GraphPoint): GraphPoint => {
    const svg = svgRef.current;
    if (!svg) return { x: camera.x, y: camera.y };
    return clientPointToSvgUser(svg, client, renderedViewBox);
  };

  const holdLabelsForGesture = () => setGestureCamera((current) => current ?? camera);

  const handleWheel = (event: ReactWheelEvent<SVGSVGElement>) => {
    event.preventDefault();
    const factor = Math.exp(-event.deltaY * WHEEL_ZOOM_SENSITIVITY);
    const point = clientToGraph({ x: event.clientX, y: event.clientY });
    const renderedCamera = camera;
    queueCameraUpdate((current) =>
      zoomCameraAtPoint(current, rebaseSvgUserPoint(point, renderedCamera, current), current.zoom * factor));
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
      // Read through the rendered camera; rebased onto the camera any queued input lands on.
      const graphMidpoint = clientToGraph(midpointOf(points[0], points[1]));
      const renderedCamera = camera;
      // A pinch changes the zoom, so titles must be refitted each frame; only a drag holds them.
      setGestureCamera(null);
      queueCameraUpdate((current) => zoomCameraAtPoint(
        current, rebaseSvgUserPoint(graphMidpoint, renderedCamera, current), current.zoom * distance / previousDistance,
      ));
      pinchState.current = { distance };
      return;
    }
    const drag = dragState.current;
    const svg = svgRef.current;
    if (!drag || drag.pointerId !== event.pointerId || !svg) return;
    if (drag.x === event.clientX && drag.y === event.clientY) return;
    const delta = clientDeltaToSvgUser(
      svg, drag, { x: event.clientX, y: event.clientY }, renderedViewBox,
    );
    // The delta is in units of the rendered zoom; a zoom still queued in state rescales it.
    const renderedZoom = camera.zoom;
    holdLabelsForGesture();
    queueCameraUpdate((current) => ({
      ...current,
      x: current.x - delta.x * renderedZoom / current.zoom,
      y: current.y - delta.y * renderedZoom / current.zoom,
    }));
    dragState.current = { pointerId: event.pointerId, x: event.clientX, y: event.clientY };
  };

  const handlePointerEnd = (event: ReactPointerEvent<SVGSVGElement>) => {
    // A busy phone can coalesce a swipe's moves away entirely; the lift point is the last move.
    if (event.type === 'pointerup') handlePointerMove(event);
    flushCameraUpdates();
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
      setGestureCamera(null);
    }
  };

  const handlePointerCancel = (event: ReactPointerEvent<SVGSVGElement>) => {
    activationTracker.current.pointerCancel(event.pointerId);
    handlePointerEnd(event);
  };

  // Capture is also released after every normal pointerup, by which point the pointer is gone; only
  // a pointer still tracked here lost capture early, and must end or it would hold titles frozen.
  const handleLostPointerCapture = (event: ReactPointerEvent<SVGSVGElement>) => {
    if (activePointers.current.has(event.pointerId)) handlePointerCancel(event);
  };

  const zoomBy = (factor: number) => {
    const center = {
      x: camera.x + GRAPH_WIDTH / camera.zoom / 2,
      y: camera.y + GRAPH_HEIGHT / camera.zoom / 2,
    };
    moveCamera((current) => zoomCameraAtPoint(current, center, current.zoom * factor));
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

  // Three layers share one box and one viewBox, so they line up exactly (letterboxing included):
  // cluster regions in a bottom SVG, the similarity lines on a canvas, then the few book-order and
  // link edges, titles and notes in the top SVG, which takes all pointer input. A canvas cannot sit
  // between two groups of one SVG; drawing the regions on the canvas instead would mean resolving
  // their color-mix tints, dash patterns and emphasis by hand, for a few dozen shapes.
  return (
    <div className={`gv-canvas${loading ? ' loading' : ''}`}>
      <svg viewBox={viewBoxAttribute} className="gv-underlay-svg" style={markScaleStyle} aria-hidden="true">
        <GraphClusterRegions
          clusters={result.clusters}
          nodesByCluster={nodesByCluster}
          selectedClusterId={selection.clusterId}
          nearSelection={nearSelection}
        />
      </svg>

      <GraphSimilarityCanvas batches={similarityLineBatches} viewBox={renderedViewBox} size={size} />

      <svg
        ref={svgRef}
        viewBox={viewBoxAttribute}
        className="gv-svg gv-svg--marks"
        style={markScaleStyle}
        onWheel={handleWheel}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerEnd}
        onPointerCancel={handlePointerCancel}
        onLostPointerCapture={handleLostPointerCapture}
      >
        <g className="gv-label-probes" aria-hidden="true">
          <text ref={(element) => { labelProbes.current.note = element; }} className="gv-node-label">{GRAPH_LABEL_CALIBRATION_TEXT}</text>
          <text ref={(element) => { labelProbes.current['note-strong'] = element; }} className="gv-node-label gv-node-label--strong">{GRAPH_LABEL_CALIBRATION_TEXT}</text>
          <text ref={(element) => { labelProbes.current.cluster = element; }} className="gv-cluster-label">{GRAPH_LABEL_CALIBRATION_TEXT}</text>
        </g>

        <GraphEdges
          priorEdges={showPriorRelationships ? result.prior_edges : NO_PRIOR_EDGES}
          linkEdges={result.link_edges}
          pointsById={pointsById}
          selectedNodeId={selection.nodeId}
          selectedClusterMemberIds={selection.clusterMemberIds}
          woven={themeStyle.graphEdge === 'weave'}
        />

        <GraphClusterLabels
          clusters={result.clusters}
          labels={labels}
          markScale={markScale}
          selectedClusterId={selection.clusterId}
          nearSelection={nearSelection}
        />

        <GraphNodeMarks
          nodes={result.nodes}
          pointsById={pointsById}
          labels={labels}
          markScale={markScale}
          graphNode={themeStyle.graphNode}
          selectedNodeId={selection.nodeId}
          selectedClusterMemberIds={selection.clusterMemberIds}
          hoveredNodeId={hoveredNodeId}
          nearSelection={nearSelection}
          onHoverNode={setHoveredNodeId}
        />
      </svg>

      <GraphCanvasTools
        toolsRef={toolsRef}
        showPriorRelationships={showPriorRelationships}
        onZoomIn={() => zoomBy(ZOOM_BUTTON_FACTOR)}
        onZoomOut={() => zoomBy(1 / ZOOM_BUTTON_FACTOR)}
        onFit={() => moveCamera(fittedCamera() ?? INITIAL_GRAPH_CAMERA)}
      />
      {loading && <div className="gv-loading-indicator">Reweaving graph…</div>}
    </div>
  );
}

function pointerDistance(points: GraphPoint[]): number {
  return Math.hypot(points[0].x - points[1].x, points[0].y - points[1].y);
}
