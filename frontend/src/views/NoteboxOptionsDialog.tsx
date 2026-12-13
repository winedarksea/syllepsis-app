// The Notebox "Filters" sheet. Sorting lives in the header's sort menu, scope in its scope menu.

import { useEffect, useRef } from 'react';
import { Dialog } from '../components/Dialog';
import { registerAndroidBackDismissal } from '../lib/androidBackDismissal';
import { NOTEBOX_CLASSIFICATIONS, type NoteboxClassification, type NoteboxFilters } from './noteboxOptions';
import { NoteboxProvenanceFields } from './notebox/NoteboxProvenanceFields';

interface NoteboxOptionsDialogProps {
  id: string;
  filters: NoteboxFilters;
  onFiltersChange: (filters: NoteboxFilters) => void;
  onDismiss: () => void;
}

export function NoteboxOptionsDialog({ id, filters, onFiltersChange, onDismiss }: NoteboxOptionsDialogProps) {
  const classificationSelect = useRef<HTMLSelectElement>(null);

  // Tauri owns system Back; listen only while the sheet is open so normal Back resumes on close.
  useEffect(() => registerAndroidBackDismissal(onDismiss), [onDismiss]);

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
          checked={filters.includePrivate}
          onChange={(event) => onFiltersChange({ ...filters, includePrivate: event.target.checked })}
        />
        Include private
      </label>
    </Dialog>
  );
}
