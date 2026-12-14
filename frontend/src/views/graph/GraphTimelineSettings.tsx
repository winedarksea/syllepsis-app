// Timeline options in the graph settings sheet: which dates place a note, how ticks aggregate, the
// colour key, and which marks get titles.

import { useStore } from '../../lib/store';
import type { TimelineDateField, TimelineGranularity } from '../../types';
import { GraphSwitchRow } from './GraphSwitchRow';

const DATE_FIELDS: { id: TimelineDateField; label: string }[] = [
  { id: 'created', label: 'created' },
  { id: 'updated', label: 'updated' },
  { id: 'scheduled', label: 'scheduled' },
  { id: 'started', label: 'started' },
  { id: 'due', label: 'due' },
  { id: 'completed', label: 'completed' },
];

const GRANULARITIES: { id: TimelineGranularity; label: string }[] = [
  { id: 'auto', label: 'Auto' },
  { id: 'hour', label: 'Hour' },
  { id: 'day', label: 'Day' },
  { id: 'month', label: 'Month' },
  { id: 'year', label: 'Year' },
];

export function GraphTimelineSettings() {
  const store = useStore();
  // A scheduled start most often ends at its due date, so offer that first.
  const timelineEndFields = [
    ...(store.timelinePrimaryDate === 'scheduled'
      ? DATE_FIELDS.filter((field) => field.id === 'due')
      : []),
    ...DATE_FIELDS.filter((field) =>
      field.id !== store.timelinePrimaryDate
      && !(store.timelinePrimaryDate === 'scheduled' && field.id === 'due')),
  ];

  return (
    <>
      <section className="gv-settings-section gv-timeline-settings">
        <label className="gv-settings-row">
          <span>Date</span>
          <select
            value={store.timelinePrimaryDate}
            onChange={(event) => {
              const nextPrimary = event.target.value as TimelineDateField;
              store.setTimelinePrimaryDate(nextPrimary);
              if (store.timelineRangeEndDate === nextPrimary) store.setTimelineRangeEndDate(null);
            }}
          >
            {DATE_FIELDS.map((field) => <option key={field.id} value={field.id}>{field.label}</option>)}
          </select>
        </label>
        <label className="gv-settings-row">
          <span>End</span>
          <select
            value={store.timelineRangeEndDate ?? ''}
            onChange={(event) =>
              store.setTimelineRangeEndDate(event.target.value === '' ? null : event.target.value as TimelineDateField)}
          >
            <option value="">(none)</option>
            {timelineEndFields.map((field) => <option key={field.id} value={field.id}>{field.label}</option>)}
          </select>
        </label>
        <label className="gv-settings-row">
          <span>Fallback</span>
          <select
            value={store.timelineFallbackDate ?? ''}
            onChange={(event) =>
              store.setTimelineFallbackDate(event.target.value === '' ? null : event.target.value as TimelineDateField)}
          >
            <option value="">(none)</option>
            {DATE_FIELDS.map((field) => <option key={field.id} value={field.id}>{field.label}</option>)}
          </select>
        </label>
        <label className="gv-settings-row">
          <span>Aggregation</span>
          <select
            value={store.timelineGranularity}
            onChange={(event) => store.setTimelineGranularity(event.target.value as TimelineGranularity)}
          >
            {GRANULARITIES.map((granularity) => <option key={granularity.id} value={granularity.id}>{granularity.label}</option>)}
          </select>
        </label>
      </section>

      <section className="gv-settings-section">
        <span className="gv-settings-label" id="graph-timeline-color-label">Color</span>
        <div className="segmented gv-settings-options" role="group" aria-labelledby="graph-timeline-color-label">
          {(['category', 'cluster'] as const).map((colorBy) => (
            <button
              type="button"
              key={colorBy}
              className={store.timelineColorBy === colorBy ? 'segmented__item is-active' : 'segmented__item'}
              aria-pressed={store.timelineColorBy === colorBy}
              onClick={() => store.setTimelineColorBy(colorBy)}
            >
              {colorBy === 'category' ? 'Category' : 'Cluster'}
            </button>
          ))}
        </div>
      </section>

      <section className="gv-settings-section">
        <GraphSwitchRow
          label="Prior relationships"
          checked={store.showTimelinePriorRelationships}
          onChange={store.setShowTimelinePriorRelationships}
        />
        <GraphSwitchRow
          label="Show all titles"
          checked={store.showAllTimelineTitles}
          onChange={store.setShowAllTimelineTitles}
        />
      </section>
    </>
  );
}
