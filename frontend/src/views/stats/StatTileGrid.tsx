// Renders a list of stat tile definitions (statTiles.ts) against one data source. Every Statistics
// tile goes through here, so a tile is added by adding a definition, not by writing JSX.

import type { StatTileDefinition } from './statTiles';

interface StatTileGridProps<Source> {
  tiles: readonly StatTileDefinition<Source>[];
  source: Source;
  /** Accessible name for the grid, so screen readers can tell the progress row from the rest. */
  ariaLabel?: string;
}

export function StatTileGrid<Source>({ tiles, source, ariaLabel }: StatTileGridProps<Source>) {
  return (
    <div className="stats-grid" role={ariaLabel ? 'group' : undefined} aria-label={ariaLabel}>
      {tiles.map((tile) => {
        const detail = tile.detail?.(source);
        const progressPercent = tile.progressPercent?.(source) ?? null;
        return (
          <div key={tile.key} className="stats-card" data-stat-tile={tile.key}>
            <div className="stats-card-value">{tile.value(source)}</div>
            <div className="stats-card-label">{tile.label}</div>
            {progressPercent !== null && (
              // The value above already states the share in text; the bar only repeats it visually.
              <div className="stats-bar-track stats-card-progress" aria-hidden="true">
                <div className="stats-bar-fill" style={{ width: `${progressPercent}%` }} />
              </div>
            )}
            {detail && <div className="stats-card-sub">{detail}</div>}
          </div>
        );
      })}
    </div>
  );
}
