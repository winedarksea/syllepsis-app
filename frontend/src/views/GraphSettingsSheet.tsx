// Graph settings, opened from the header's settings shortcut: a bottom sheet on phones, a dialog on
// wider screens. Similarity gets a full-width slider with the connection count under it; the
// algorithm names and knobs wait behind Advanced. Timeline has its own date and colour options.

import { Dialog } from '../components/Dialog';
import { useStore, type GraphTitleMode } from '../lib/store';
import { CLUSTER_PRESETS } from './graph/graphClusterPresets';
import { GraphSwitchRow } from './graph/GraphSwitchRow';
import { GraphTimelineSettings } from './graph/GraphTimelineSettings';
import './GraphSettingsSheet.css';

const SIMILARITY_MIN = 0.05;
const SIMILARITY_MAX = 0.95;
const SIMILARITY_STEP = 0.01;

// Bounds the clustering backends accept; Communities' graph stays connected with fewer neighbours.
const UMAP_NEIGHBORS_RANGE = { min: 5, communitiesMin: 3, max: 100 } as const;
const KMEANS_THEME_COUNT_RANGE = { min: 2, max: 12 } as const;
const LOUVAIN_RESOLUTION_RANGE = { min: 0.25, max: 2, step: 0.05 } as const;
const HDBSCAN_MIN_CLUSTER_SIZE_RANGE = { min: 2, max: 50 } as const;
const WHOLE_NUMBER_STEP = 1;

const TITLE_MODE_ORDER: readonly GraphTitleMode[] = ['auto', 'selected'];
const TITLE_MODE_TEXT: Record<GraphTitleMode, { label: string; explanation: string }> = {
  auto: { label: 'Auto', explanation: 'Show titles where they fit. Tap any note to see its title.' },
  selected: { label: 'Selected only', explanation: 'Only the selected note has a title on the map.' },
};

interface GraphSettingsSheetProps {
  id: string;
  open: boolean;
  onClose: () => void;
  timeline: boolean;
  clusters: boolean;
  visibleSemanticEdges: number;
}

export function GraphSettingsSheet({ id, open, onClose, timeline, clusters, visibleSemanticEdges }: GraphSettingsSheetProps) {
  return (
    <Dialog
      id={id}
      open={open}
      onClose={onClose}
      title="Graph settings"
      size="sm"
      sheet
      className="gv-settings-sheet"
      backdropClassName="gv-settings-backdrop"
      actions={<button type="button" className="btn btn--primary gv-settings-done" onClick={onClose}>Done</button>}
    >
      {timeline ? <GraphTimelineSettings /> : (
        <SimilarityAndTitleSettings clusters={clusters} visibleSemanticEdges={visibleSemanticEdges} />
      )}
    </Dialog>
  );
}

function SimilarityAndTitleSettings({ clusters, visibleSemanticEdges }: { clusters: boolean; visibleSemanticEdges: number }) {
  const store = useStore();
  const similarityPercent = Math.round(store.graphSimilarityThreshold * 100);
  return (
    <>
      <section className="gv-settings-section gv-threshold-control">
        <div className="gv-settings-row">
          <label htmlFor="graph-similarity">Similarity</label>
          <output htmlFor="graph-similarity">{similarityPercent}%</output>
        </div>
        <input
          id="graph-similarity"
          type="range"
          min={SIMILARITY_MIN}
          max={SIMILARITY_MAX}
          step={SIMILARITY_STEP}
          value={store.graphSimilarityThreshold}
          aria-valuetext={`${similarityPercent} percent, ${visibleSemanticEdges} connections`}
          onChange={(event) => store.setGraphSimilarityThreshold(Number(event.target.value))}
        />
        <p className="gv-settings-hint">
          {visibleSemanticEdges === 1 ? '1 connection' : `${visibleSemanticEdges} connections`}
        </p>
      </section>

      <section className="gv-settings-section">
        <GraphSwitchRow
          label="Prior relationships"
          checked={store.showGraphPriorRelationships}
          onChange={store.setShowGraphPriorRelationships}
        />
      </section>

      <section className="gv-settings-section">
        <span className="gv-settings-label" id="graph-title-mode-label">Note titles</span>
        <div className="segmented gv-settings-options" role="group" aria-labelledby="graph-title-mode-label">
          {TITLE_MODE_ORDER.map((mode) => (
            <button
              type="button"
              key={mode}
              className={store.graphTitleMode === mode ? 'segmented__item is-active' : 'segmented__item'}
              aria-pressed={store.graphTitleMode === mode}
              onClick={() => store.setGraphTitleMode(mode)}
            >
              {TITLE_MODE_TEXT[mode].label}
            </button>
          ))}
        </div>
        <p className="gv-settings-hint">{TITLE_MODE_TEXT[store.graphTitleMode].explanation}</p>
      </section>

      {clusters && <AdvancedClusterSettings />}
    </>
  );
}

function AdvancedClusterSettings() {
  const store = useStore();
  const preset = CLUSTER_PRESETS.find((candidate) => candidate.id === store.graphMode);
  const neighbors = store.graphMode === 'pillars'
    ? store.graphPillarsNeighbors
    : store.graphMode === 'communities'
      ? store.graphCommunitiesNeighbors
      : store.graphDensityNeighbors;
  const setNeighbors = store.graphMode === 'pillars'
    ? store.setGraphPillarsNeighbors
    : store.graphMode === 'communities'
      ? store.setGraphCommunitiesNeighbors
      : store.setGraphDensityNeighbors;
  const automatic = store.graphAutomaticClusterDefaults;
  return (
    <details
      className="gv-settings-section gv-settings-advanced"
      open={store.graphAdvancedOpen}
      onToggle={(event) => store.setGraphAdvancedOpen(event.currentTarget.open)}
    >
      <summary>Advanced{preset ? ` · ${preset.algorithm}` : ''}</summary>
      <GraphSwitchRow
        label="Automatic defaults"
        checked={automatic}
        onChange={store.setGraphAutomaticClusterDefaults}
      />
      <GraphNumberControl
        label="UMAP neighbors"
        value={neighbors}
        min={store.graphMode === 'communities' ? UMAP_NEIGHBORS_RANGE.communitiesMin : UMAP_NEIGHBORS_RANGE.min}
        max={UMAP_NEIGHBORS_RANGE.max}
        step={WHOLE_NUMBER_STEP}
        disabled={automatic}
        onChange={setNeighbors}
      />
      {store.graphMode === 'pillars' && (
        <GraphNumberControl label="Themes" value={store.graphKmeansK} min={KMEANS_THEME_COUNT_RANGE.min} max={KMEANS_THEME_COUNT_RANGE.max} step={WHOLE_NUMBER_STEP} disabled={automatic} onChange={store.setGraphKmeansK} />
      )}
      {store.graphMode === 'communities' && (
        <GraphNumberControl label="Resolution" value={store.graphLouvainResolution} min={LOUVAIN_RESOLUTION_RANGE.min} max={LOUVAIN_RESOLUTION_RANGE.max} step={LOUVAIN_RESOLUTION_RANGE.step} disabled={automatic} onChange={store.setGraphLouvainResolution} />
      )}
      {store.graphMode === 'density' && (
        <GraphNumberControl label="Minimum cluster" value={store.graphHdbscanMinClusterSize} min={HDBSCAN_MIN_CLUSTER_SIZE_RANGE.min} max={HDBSCAN_MIN_CLUSTER_SIZE_RANGE.max} step={WHOLE_NUMBER_STEP} disabled={automatic} onChange={store.setGraphHdbscanMinClusterSize} />
      )}
    </details>
  );
}

function GraphNumberControl({ label, value, min, max, step, disabled, onChange }: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  disabled?: boolean;
  onChange: (value: number) => void;
}) {
  return (
    <label className="gv-settings-row gv-number-control">
      <span>{label}</span>
      <input type="number" value={value} min={min} max={max} step={step} disabled={disabled} onChange={(event) => {
          // A field mid-edit (cleared, or just "-") is not a value; storing it would cluster with 0.
          if (event.target.value !== '' && Number.isFinite(event.target.valueAsNumber)) onChange(event.target.valueAsNumber);
        }} />
    </label>
  );
}
