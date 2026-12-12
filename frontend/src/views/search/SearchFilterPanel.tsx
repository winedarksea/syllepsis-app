// The Search view's collapsible filter panel. Edits the whole SearchFilterState through one
// `onChange`, so the view holds a single filters object.

import { useId, useState } from 'react';
import type { NoteVisibility, SearchResults } from '../../types';
import {
  ALL_SEARCH_CLASSIFICATIONS, ALL_SEARCH_OBJECT_TYPES, FRESHNESS_PRESETS, LENGTH_PRESETS,
  SEARCH_VISIBILITY_LABELS, SEARCH_VISIBILITY_OPTIONS, searchClassificationLabel, searchObjectTypeLabel, toggledListItem,
  type SearchFilterState,
} from './searchFilters';

/** Category facets shown before "+N more". */
const COLLAPSED_FACET_COUNT = 8;

interface SearchFilterPanelProps {
  id: string;
  filters: SearchFilterState;
  onChange: (filters: SearchFilterState) => void;
  facets: SearchResults['facets'];
  activeFilterCount: number;
  onClearAll: () => void;
}

export function SearchFilterPanel({ id, filters, onChange, facets, activeFilterCount, onClearAll }: SearchFilterPanelProps) {
  const [showAllFacets, setShowAllFacets] = useState(false);
  const labelIdPrefix = useId();
  const update = (changes: Partial<SearchFilterState>) => onChange({ ...filters, ...changes });
  const displayedFacets = showAllFacets ? facets : facets.slice(0, COLLAPSED_FACET_COUNT);

  return (
    <div className="sv-filter-panel" id={id}>
      <div className="sv-filter-row">
        <label className="sv-filter-label" htmlFor={`${labelIdPrefix}-visibility`}>Visibility</label>
        <select
          id={`${labelIdPrefix}-visibility`}
          className="sv-filter-select"
          value={filters.visibility}
          onChange={(event) => update({ visibility: event.target.value as NoteVisibility })}
          disabled={filters.allBooks}
        >
          {SEARCH_VISIBILITY_OPTIONS.map((visibility) => (
            <option key={visibility} value={visibility}>{SEARCH_VISIBILITY_LABELS[visibility]}</option>
          ))}
        </select>
      </div>

      <div className="sv-filter-row">
        <label className="sv-filter-label" htmlFor={`${labelIdPrefix}-updated`}>Updated</label>
        <select
          id={`${labelIdPrefix}-updated`}
          className="sv-filter-select"
          value={filters.freshnessIndex}
          onChange={(event) => update({ freshnessIndex: Number(event.target.value) })}
        >
          {FRESHNESS_PRESETS.map((preset, index) => (
            <option key={preset.label} value={index}>{preset.label}</option>
          ))}
        </select>
      </div>

      <div className="sv-filter-row">
        <label className="sv-filter-label" htmlFor={`${labelIdPrefix}-length`}>Length</label>
        <select
          id={`${labelIdPrefix}-length`}
          className="sv-filter-select"
          value={filters.lengthIndex}
          onChange={(event) => update({ lengthIndex: Number(event.target.value) })}
        >
          {LENGTH_PRESETS.map((preset, index) => (
            <option key={preset.label} value={index}>{preset.label}</option>
          ))}
        </select>
      </div>

      <div className="sv-filter-row sv-filter-row--top" role="group" aria-labelledby={`${labelIdPrefix}-storage`}>
        <span className="sv-filter-label" id={`${labelIdPrefix}-storage`}>Storage</span>
        <div className="sv-filter-checkgroup">
          {ALL_SEARCH_OBJECT_TYPES.map((objectType) => (
            <label key={objectType} className="sv-filter-check">
              <input
                type="checkbox"
                checked={filters.objectTypes.includes(objectType)}
                onChange={() => update({ objectTypes: toggledListItem(filters.objectTypes, objectType) })}
              />
              {searchObjectTypeLabel(objectType)}
            </label>
          ))}
        </div>
      </div>

      <div className="sv-filter-row sv-filter-row--top" role="group" aria-labelledby={`${labelIdPrefix}-classification`}>
        <span className="sv-filter-label" id={`${labelIdPrefix}-classification`}>Classification</span>
        <div className="sv-filter-checkgroup">
          {ALL_SEARCH_CLASSIFICATIONS.map((classification) => (
            <label key={classification} className="sv-filter-check">
              <input
                type="checkbox"
                checked={filters.classifications.includes(classification)}
                onChange={() => update({ classifications: toggledListItem(filters.classifications, classification) })}
              />
              {searchClassificationLabel(classification)}
            </label>
          ))}
        </div>
      </div>

      <div className="sv-filter-row">
        <label className="sv-filter-check sv-filter-label">
          <input
            type="checkbox"
            checked={filters.starredOnly}
            onChange={(event) => update({ starredOnly: event.target.checked })}
          />
          Starred only
        </label>
      </div>

      <div className="sv-filter-row">
        <label className="sv-filter-check sv-filter-label">
          <input
            type="checkbox"
            checked={filters.allBooks}
            onChange={(event) => update({ allBooks: event.target.checked })}
          />
          Search all books
        </label>
      </div>

      {!filters.allBooks && facets.length > 0 && (
        <div className="sv-filter-row sv-filter-row--top" role="group" aria-labelledby={`${labelIdPrefix}-categories`}>
          <span className="sv-filter-label" id={`${labelIdPrefix}-categories`}>Categories</span>
          <div className="sv-facets-inline">
            {displayedFacets.map((facet) => (
              <button
                key={facet.category}
                type="button"
                className={`sv-facet ${filters.categories.includes(facet.category) ? 'active' : ''}`}
                aria-pressed={filters.categories.includes(facet.category)}
                onClick={() => update({ categories: toggledListItem(filters.categories, facet.category) })}
              >
                #{facet.category} <span className="sv-facet-count">{facet.count}</span>
              </button>
            ))}
            {facets.length > COLLAPSED_FACET_COUNT && (
              <button type="button" className="sv-facets-more" onClick={() => setShowAllFacets((shown) => !shown)}>
                {showAllFacets ? 'Show less' : `+${facets.length - COLLAPSED_FACET_COUNT} more`}
              </button>
            )}
          </div>
        </div>
      )}

      {activeFilterCount > 0 && (
        <div className="sv-filter-row sv-filter-actions">
          <button type="button" className="btn btn--ghost btn--sm sv-filter-clear" onClick={onClearAll}>Clear all filters</button>
        </div>
      )}
    </div>
  );
}
