// The Search view's Filters dialog, opened from the header's "Filters (n)" button like the Notebox
// Filters sheet. Changes apply as they are made (the results behind update live); Done closes.
// Edits the whole SearchFilterState through one `onChange`, so the view holds one filters object.

import { useEffect, useId, useRef, useState } from 'react';
import { Dialog } from '../../components/Dialog';
import { registerAndroidBackDismissal } from '../../lib/androidBackDismissal';
import { NOTE_PROVENANCE_CHOICES, NOTE_PROVENANCE_LABELS } from '../../lib/noteSource';
import type { NoteProvenanceFilter, NoteVisibility, SearchResults } from '../../types';
import {
  ALL_SEARCH_CLASSIFICATIONS, ALL_SEARCH_OBJECT_TYPES, FRESHNESS_PRESETS, LENGTH_PRESETS,
  SEARCH_VISIBILITY_LABELS, SEARCH_VISIBILITY_OPTIONS, searchClassificationLabel, searchObjectTypeLabel, toggledListItem,
  OTHER_BOOKS_SCOPE_LABEL, OTHER_BOOKS_SCOPE_NOTE, type SearchFilterState,
} from './searchFilters';
import './SearchFiltersDialog.css';

/** Category facets shown before "+N more". */
const COLLAPSED_FACET_COUNT = 8;

export const SEARCH_FILTERS_DIALOG_TITLE = 'Search filters';

interface SearchFiltersDialogProps {
  /** Panel id, for the trigger's aria-controls. */
  id: string;
  filters: SearchFilterState;
  onChange: (filters: SearchFilterState) => void;
  facets: SearchResults['facets'];
  activeFilterCount: number;
  onClearAll: () => void;
  onDismiss: () => void;
}

export function SearchFiltersDialog({
  id, filters, onChange, facets, activeFilterCount, onClearAll, onDismiss,
}: SearchFiltersDialogProps) {
  const labelIdPrefix = useId();
  const scopeCheckbox = useRef<HTMLInputElement>(null);
  const update = (changes: Partial<SearchFilterState>) => onChange({ ...filters, ...changes });

  // Tauri owns system Back; listen only while the dialog is open so normal Back resumes on close.
  useEffect(() => registerAndroidBackDismissal(onDismiss), [onDismiss]);

  return (
    <Dialog
      open
      onClose={onDismiss}
      id={id}
      title={SEARCH_FILTERS_DIALOG_TITLE}
      size="md"
      className="search-filters-dialog"
      backdropClassName="search-filters-backdrop"
      initialFocusRef={scopeCheckbox}
      actions={(
        <>
          {activeFilterCount > 0 && (
            <button type="button" className="btn btn--ghost sv-filter-clear" onClick={onClearAll}>Clear all filters</button>
          )}
          <button type="button" className="btn btn--primary" onClick={onDismiss}>Done</button>
        </>
      )}
    >
      <div className="sv-filter-row sv-filter-row--top">
        <label className="sv-filter-check sv-filter-label">
          <input
            ref={scopeCheckbox}
            type="checkbox"
            checked={filters.allBooks}
            onChange={(event) => update({ allBooks: event.target.checked })}
          />
          {OTHER_BOOKS_SCOPE_LABEL}
        </label>
        {filters.allBooks && <p className="sv-filter-scope-note">{OTHER_BOOKS_SCOPE_NOTE}</p>}
      </div>

      {!filters.allBooks && (
        <ThisBookFilterRows filters={filters} update={update} facets={facets} labelIdPrefix={labelIdPrefix} />
      )}
    </Dialog>
  );
}

interface ThisBookFilterRowsProps {
  filters: SearchFilterState;
  update: (changes: Partial<SearchFilterState>) => void;
  facets: SearchResults['facets'];
  labelIdPrefix: string;
}

/** The filters that apply only to the open book; hidden in the other-books scope. */
function ThisBookFilterRows({ filters, update, facets, labelIdPrefix }: ThisBookFilterRowsProps) {
  const [showAllFacets, setShowAllFacets] = useState(false);
  const displayedFacets = showAllFacets ? facets : facets.slice(0, COLLAPSED_FACET_COUNT);
  return (
    <>
      <div className="sv-filter-row">
        <label className="sv-filter-label" htmlFor={`${labelIdPrefix}-visibility`}>Visibility</label>
        <select
          id={`${labelIdPrefix}-visibility`}
          className="sv-filter-select"
          value={filters.visibility}
          onChange={(event) => update({ visibility: event.target.value as NoteVisibility })}
        >
          {SEARCH_VISIBILITY_OPTIONS.map((visibility) => (
            <option key={visibility} value={visibility}>{SEARCH_VISIBILITY_LABELS[visibility]}</option>
          ))}
        </select>
      </div>

      <div className="sv-filter-row">
        <label className="sv-filter-label" htmlFor={`${labelIdPrefix}-provenance`}>Show</label>
        <select
          id={`${labelIdPrefix}-provenance`}
          className="sv-filter-select"
          value={filters.provenance}
          onChange={(event) => update({ provenance: event.target.value as NoteProvenanceFilter })}
        >
          {NOTE_PROVENANCE_CHOICES.map((choice) => (
            <option key={choice} value={choice}>{NOTE_PROVENANCE_LABELS[choice]}</option>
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

      {facets.length > 0 && (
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
    </>
  );
}
