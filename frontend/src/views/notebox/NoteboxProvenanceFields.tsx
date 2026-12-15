// The Filters sheet's provenance fields: "Show: All notes / Sources / My notes", and, while a source
// badge has narrowed the list, which source it is with a way back to every note.

import { NOTE_PROVENANCE_CHOICES, NOTE_PROVENANCE_LABELS } from '../../lib/noteSource';
import type { NoteProvenanceFilter } from '../../types';
import type { NoteboxFilters } from '../noteboxOptions';
import './NoteboxProvenanceFields.css';
import { filtersWithoutSourceListing, filtersWithProvenance } from './noteboxSourceFilterRequest';

interface NoteboxProvenanceFieldsProps {
  filters: NoteboxFilters;
  onFiltersChange: (filters: NoteboxFilters) => void;
}

export function NoteboxProvenanceFields({ filters, onFiltersChange }: NoteboxProvenanceFieldsProps) {
  return (
    <>
      <label className="notebox-options-field">
        Show
        <select
          value={filters.provenance}
          onChange={(event) => onFiltersChange(filtersWithProvenance(filters, event.target.value as NoteProvenanceFilter))}
        >
          {NOTE_PROVENANCE_CHOICES.map((choice) => (
            <option key={choice} value={choice}>{NOTE_PROVENANCE_LABELS[choice]}</option>
          ))}
        </select>
      </label>
      {filters.fromSource && (
        <div className="notebox-options-source">
          <span>Only notes from <strong>{filters.fromSource.title}</strong></span>
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            onClick={() => onFiltersChange(filtersWithoutSourceListing(filters))}
          >
            Show every source
          </button>
        </div>
      )}
    </>
  );
}
