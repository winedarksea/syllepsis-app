// The Notebox "Filters" sheet. Sorting lives in the header's sort menu, scope in its scope menu.

import { useRef } from 'react';
import { Dialog } from '../components/Dialog';
import { NOTEBOX_CLASSIFICATIONS, type NoteboxClassification, type NoteboxFilters } from './noteboxOptions';
import { NoteboxProvenanceFields } from './notebox/NoteboxProvenanceFields';

interface NoteboxOptionsDialogProps {
  id: string;
  filters: NoteboxFilters;
  onFiltersChange: (filters: NoteboxFilters) => void;
  onDismiss: () => void;
  /** Orphans in the list's notes, counted by core; null until read. */
  orphanCount: number | null;
}

export function NoteboxOptionsDialog({ id, filters, onFiltersChange, onDismiss, orphanCount }: NoteboxOptionsDialogProps) {
  const classificationSelect = useRef<HTMLSelectElement>(null);

  return (
    <Dialog
      open
      onClose={onDismiss}
      id={id}
      title="Filters"
      size="sm"
      className="notebox-options"
      backdropClassName="notebox-options-backdrop"
      sheet
      initialFocusRef={classificationSelect}
      actions={
        <button type="button" className="btn btn--primary notebox-options-done" onClick={onDismiss}>Done</button>
      }
    >
      <label className="notebox-options-field">
        Classification
        <select
          ref={classificationSelect}
          value={filters.classification}
          onChange={(event) => onFiltersChange({
            ...filters, classification: event.target.value as NoteboxClassification,
          })}
        >
          {Object.entries(NOTEBOX_CLASSIFICATIONS).map(([value, label]) => (
            <option key={value} value={value}>{label}</option>
          ))}
        </select>
      </label>
      <NoteboxProvenanceFields filters={filters} onFiltersChange={onFiltersChange} />
      <label className="notebox-options-choice">
        <input
          type="checkbox"
          checked={filters.includeArchived}
          onChange={(event) => onFiltersChange({ ...filters, includeArchived: event.target.checked })}
        />
        Include archived
      </label>
      <label className="notebox-options-choice">
        <input
          type="checkbox"
          checked={filters.orphansOnly}
          onChange={(event) => onFiltersChange({ ...filters, orphansOnly: event.target.checked })}
        />
        No incoming links or category{orphanCount === null ? '' : ` (${orphanCount})`}
      </label>
      <label className="notebox-options-choice">
        <input
          type="checkbox"
          checked={filters.includePrivate}
          onChange={(event) => onFiltersChange({ ...filters, includePrivate: event.target.checked })}
        />
        Include private
      </label>
    </Dialog>
  );
}
