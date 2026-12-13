import { useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { refreshSidebarSummary } from '../lib/sidebarRefresh';
import type { GraphAnalysisNode, GraphAnalysisRequest, GraphAnalysisResult, LocalModelAvailability } from '../types';
import { GraphCanvas } from './GraphCanvas';
import { GraphClusterPanel } from './GraphClusterPanel';
import { GraphControls } from './GraphControls';
import { TimelineCanvas } from './TimelineCanvas';
import { filterSemanticEdges } from './graphGeometry';
import { modelUnavailableReason } from '../lib/modelAvailability';
import { GraphNameClusterDialog } from './graph/GraphNameClusterDialog';
import { recallGraphCamera, rememberGraphCamera } from './graph/graphViewMemory';
import { useGraphSelection } from './graph/useGraphSelection';
import './GraphView.css';

const EMBEDDING_COVERAGE_REFRESH_MS = 3_000;

export function GraphView() {
  const store = useStore();
  const [result, setResult] = useState<GraphAnalysisResult | null>(null);
  const [completedRequestKey, setCompletedRequestKey] = useState('');
  const [requestError, setRequestError] = useState<{ key: string; message: string } | null>(null);
  const [modelDownloadError, setModelDownloadError] = useState<string | null>(null);
  const [modelDownloadInProgress, setModelDownloadInProgress] = useState(false);
  const [embeddingModelRevision, setEmbeddingModelRevision] = useState(0);
  // Null until the book config is read, so "Prepare embeddings" cannot download a guessed model.
  const [embeddingModelId, setEmbeddingModelId] = useState<string | null>(null);
  const [localModelAvailability, setLocalModelAvailability] = useState<LocalModelAvailability | null>(null);
  // Bumped after "Name this cluster" saved: the members' categories, and so the labels, changed.
  const [categoryWriteRevision, setCategoryWriteRevision] = useState(0);
  // A snapshot, so the dialog and its report outlive the re-analysis that the write triggers.
  const [clusterBeingNamed, setClusterBeingNamed] = useState<{ label: string; members: readonly GraphAnalysisNode[] } | null>(null);
  const requestSequence = useRef(0);
  const bookPath = store.book?.path ?? null;
  const graphSelection = useGraphSelection(result, bookPath);

  useEffect(() => {
    api.getBookConfig()
      .then((config) => setEmbeddingModelId(config.embedding.model_id))
      .catch((nextError) => setModelDownloadError(String(nextError)));
    api.localModelAvailability()
      .then(setLocalModelAvailability)
      .catch((nextError) => setModelDownloadError(String(nextError)));
  }, []);
  // Offer the download only where the model can run (Android has no local runtime; small
  // devices are below its RAM floor): say why instead of a button that can only fail.
  const embeddingModelUnavailableReason = embeddingModelId === null
    ? null
    : modelUnavailableReason(localModelAvailability, embeddingModelId);

  const request = useMemo<GraphAnalysisRequest>(() => ({
    mode: store.graphMode,
    automatic_cluster_defaults: store.graphAutomaticClusterDefaults,
    umap_neighbors: store.graphMode === 'pillars'
      ? store.graphPillarsNeighbors
      : store.graphMode === 'communities'
        ? store.graphCommunitiesNeighbors
        : store.graphMode === 'density'
          ? store.graphDensityNeighbors
          : 15,
    kmeans_k: store.graphKmeansK,
    louvain_resolution: store.graphLouvainResolution,
    hdbscan_min_cluster_size: store.graphHdbscanMinClusterSize,
    timeline_primary_date: store.timelinePrimaryDate,
    timeline_fallback_date: store.timelineFallbackDate,
    timeline_range_end_date: store.timelineRangeEndDate,
    timeline_granularity: store.timelineGranularity,
    timeline_color_by: store.timelineColorBy,
  }), [
    store.graphMode,
    store.graphAutomaticClusterDefaults,
    store.graphPillarsNeighbors,
    store.graphCommunitiesNeighbors,
    store.graphDensityNeighbors,
    store.graphKmeansK,
    store.graphLouvainResolution,
    store.graphHdbscanMinClusterSize,
    store.timelinePrimaryDate,
    store.timelineFallbackDate,
    store.timelineRangeEndDate,
    store.timelineGranularity,
    store.timelineColorBy,
  ]);
  const requestKey = useMemo(() => JSON.stringify(request), [request]);

  useEffect(() => {
    const sequence = ++requestSequence.current;
    api.graphAnalysis(request)
      .then((nextResult) => {
        if (requestSequence.current === sequence) {
          setResult(nextResult);
          setRequestError(null);
          setCompletedRequestKey(requestKey);
        }
      })
      .catch((nextError) => {
        if (requestSequence.current === sequence) {
          setRequestError({ key: requestKey, message: String(nextError) });
          setCompletedRequestKey(requestKey);
        }
      });
  }, [request, requestKey, embeddingModelRevision, categoryWriteRevision]);

  useEffect(() => {
    const clusterMode = result?.mode === 'pillars'
      || result?.mode === 'communities'
      || result?.mode === 'density';
    if (!clusterMode || result.provider.semantic) return;
    const refreshTimer = window.setInterval(
      () => setEmbeddingModelRevision((revision) => revision + 1),
      EMBEDDING_COVERAGE_REFRESH_MS,
    );
    return () => window.clearInterval(refreshTimer);
  }, [result]);

  const downloadEmbeddingModel = async () => {
    if (embeddingModelId === null) return;
    setModelDownloadInProgress(true);
    setModelDownloadError(null);
    try {
      await api.downloadBuiltinModel(embeddingModelId);
      setEmbeddingModelRevision((revision) => revision + 1);
    } catch (nextError) {
      setModelDownloadError(String(nextError));
    } finally {
      setModelDownloadInProgress(false);
    }
  };

  const loading = completedRequestKey !== requestKey;
  const error = requestError?.key === requestKey ? requestError.message : null;

  const visibleSemanticEdges = useMemo(
    () => filterSemanticEdges(result?.semantic_edges ?? [], store.graphSimilarityThreshold),
    [result, store.graphSimilarityThreshold],
  );

  if (!result && loading) return <div className="gv-state">Mapping your notes…</div>;
  if (!result && error) return <div className="gv-state gv-error">{error}</div>;
  if (!result || result.nodes.length === 0) return <div className="gv-state">No notes to graph yet.</div>;

  return (
    <div className="gv-root">
      <GraphControls visibleSemanticEdges={visibleSemanticEdges.length} />
      {(error || modelDownloadError) && (
        <div className="gv-error-banner">{modelDownloadError ?? error}</div>
      )}
      <div className="gv-provider-note">
        {result.mode === 'categories' || result.mode === 'timeline'
          ? (result.mode === 'categories' ? 'Category' : 'Timeline')
          : result.provider.semantic
          ? `Semantic layout · ${result.provider.id}`
          : (
            <>
              <span>
                {`Embedding coverage ${result.summary.embedded_note_count}/${result.summary.note_count} · showing category fallback`}
              </span>
              {embeddingModelUnavailableReason ? (
                <span className="gv-model-unavailable">{`Semantic layout: ${embeddingModelUnavailableReason.toLowerCase()}`}</span>
              ) : (
                <button
                  className="gv-model-download"
                  type="button"
                  disabled={modelDownloadInProgress || embeddingModelId === null}
                  onClick={downloadEmbeddingModel}
                >
                  {modelDownloadInProgress ? 'Preparing EmbeddingGemma…' : 'Prepare embeddings'}
                </button>
              )}
            </>
          )}
      </div>
      {result.mode === 'timeline' ? (
        <TimelineCanvas
          result={result}
          showAllTitles={store.showAllGraphTitles}
          showPriorRelationships={store.showTimelinePriorRelationships}
          colorBy={store.timelineColorBy}
          loading={loading}
          onOpenNote={store.openEditor}
        />
      ) : (
        <div className="gv-body">
          <GraphCanvas
            result={result}
            semanticEdges={visibleSemanticEdges}
            showAllTitles={store.showAllGraphTitles}
            showPriorRelationships={store.showGraphPriorRelationships}
            loading={loading}
            onSelectNode={graphSelection.selectNode}
            selection={graphSelection.canvasSelection}
            initialCamera={recallGraphCamera(bookPath)}
            onCameraChange={(camera) => rememberGraphCamera(bookPath, camera)}
          />
          <GraphClusterPanel
            result={result}
            selection={graphSelection.selection}
            onSelectCluster={graphSelection.selectCluster}
            onSelectNode={graphSelection.selectNode}
            onClearSelection={graphSelection.clearSelection}
            onOpenNote={(noteId) => store.openEditor(noteId, 'read')}
            onNameCluster={(cluster, members) => setClusterBeingNamed({ label: cluster.label, members })}
            focusRestoredSelection={graphSelection.selectionWasRestored}
          />
        </div>
      )}
      {clusterBeingNamed && (
        <GraphNameClusterDialog
          clusterLabel={clusterBeingNamed.label}
          members={clusterBeingNamed.members}
          categories={store.categories}
          onClose={() => setClusterBeingNamed(null)}
          onCategoryAdded={() => {
            refreshSidebarSummary();
            setCategoryWriteRevision((revision) => revision + 1);
          }}
        />
      )}
    </div>
  );
}
