// The Graph header, two rows on phones (56px title row, 48px method row): Graph, the organization
// picker and a settings shortcut that shows the similarity cut-off; under Clusters, the three
// plain-language methods. Everything else (similarity slider, titles, algorithm knobs, timeline
// dates) lives in the settings sheet so the map keeps the height.

import { useState } from 'react';
import { Icon } from '../components/Icon';
import { PageHeader } from '../components/PageHeader';
import { useStore } from '../lib/store';
import type { ClustersPreset } from '../lib/store';
import type { GraphMode } from '../types';
import { GraphSettingsSheet } from './GraphSettingsSheet';
import { CLUSTER_PRESETS } from './graph/graphClusterPresets';

type TopMode = 'categories' | 'clusters' | 'timeline';

const TOP_MODES: { id: TopMode; label: string }[] = [
  { id: 'categories', label: 'Categories' },
  { id: 'clusters', label: 'Clusters' },
  { id: 'timeline', label: 'Timeline' },
];

const SETTINGS_ICON_SIZE = 20;
const SETTINGS_SHEET_ID = 'graph-settings-sheet';

function topModeOf(mode: GraphMode): TopMode {
  if (mode === 'categories') return 'categories';
  if (mode === 'timeline') return 'timeline';
  return 'clusters';
}

interface GraphControlsProps {
  visibleSemanticEdges: number;
}

export function GraphControls({ visibleSemanticEdges }: GraphControlsProps) {
  const store = useStore();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const topMode = topModeOf(store.graphMode);
  const similarityPercent = Math.round(store.graphSimilarityThreshold * 100);

  const selectTopMode = (next: TopMode) => {
    if (next === 'categories') store.setGraphMode('categories');
    else if (next === 'timeline') store.setGraphMode('timeline');
    else store.setGraphMode(store.clustersPreset);
  };

  const selectPreset = (preset: ClustersPreset) => {
    store.setClustersPreset(preset);
    store.setGraphMode(preset);
  };

  const methodRow = topMode === 'clusters' ? (
    <div className="gv-method-row">
      <div className="segmented gv-method-segments" role="group" aria-label="Cluster method">
        {CLUSTER_PRESETS.map((preset) => (
          <button
            type="button"
            key={preset.id}
            className={store.graphMode === preset.id ? 'segmented__item is-active' : 'segmented__item'}
            aria-pressed={store.graphMode === preset.id}
            onClick={() => selectPreset(preset.id)}
          >
            {preset.label}
          </button>
        ))}
      </div>
      {/* When the three names would crowd (narrow phone, large text), one full-width picker. */}
      <select
        className="gv-method-select"
        aria-label="Cluster method"
        value={store.graphMode}
        onChange={(event) => selectPreset(event.target.value as ClustersPreset)}
      >
        {CLUSTER_PRESETS.map((preset) => <option key={preset.id} value={preset.id}>{preset.label}</option>)}
      </select>
    </div>
  ) : undefined;

  return (
    <>
      <PageHeader title="Graph" toolsBesideTitle showSearch={false} secondary={methodRow}>
        <div className="segmented gv-mode-segments" role="group" aria-label="Graph organization">
          {TOP_MODES.map((mode) => (
            <button
              type="button"
              key={mode.id}
              className={topMode === mode.id ? 'segmented__item is-active' : 'segmented__item'}
              aria-pressed={topMode === mode.id}
              onClick={() => selectTopMode(mode.id)}
            >
              {mode.label}
            </button>
          ))}
        </div>
        <select
          className="gv-mode-select"
          aria-label="Graph organization"
          value={topMode}
          onChange={(event) => selectTopMode(event.target.value as TopMode)}
        >
          {TOP_MODES.map((mode) => <option key={mode.id} value={mode.id}>{mode.label}</option>)}
        </select>
        <button
          type="button"
          className="btn btn--ghost gv-settings-button"
          aria-label={topMode === 'timeline' ? 'Graph settings' : `Graph settings, similarity ${similarityPercent}%`}
          title="Graph settings"
          aria-haspopup="dialog"
          aria-expanded={settingsOpen}
          aria-controls={settingsOpen ? SETTINGS_SHEET_ID : undefined}
          onClick={(event) => {
            // Safari and Android WebView do not focus a clicked button; the sheet returns focus here.
            event.currentTarget.focus({ preventScroll: true });
            setSettingsOpen(true);
          }}
        >
          <Icon name="tune" size={SETTINGS_ICON_SIZE} />
          {topMode !== 'timeline' && <span className="gv-settings-value" aria-hidden="true">{similarityPercent}%</span>}
        </button>
      </PageHeader>
      <GraphSettingsSheet
        id={SETTINGS_SHEET_ID}
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        timeline={topMode === 'timeline'}
        clusters={topMode === 'clusters'}
        visibleSemanticEdges={visibleSemanticEdges}
      />
    </>
  );
}
