import type { ClustersPreset } from '../../lib/store';

// The three clustering algorithms, surfaced as presets under "Clusters". The header shows the
// plain-language names; the settings sheet's Advanced section names the algorithm behind each.
export const CLUSTER_PRESETS: { id: ClustersPreset; label: string; algorithm: string }[] = [
  { id: 'pillars', label: 'Themes', algorithm: 'k-means' },
  { id: 'communities', label: 'Communities', algorithm: 'Louvain' },
  { id: 'density', label: 'Regions', algorithm: 'HDBSCAN' },
];
