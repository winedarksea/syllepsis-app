import { useEffect, useRef } from 'react';
import { Dialog } from '../components/Dialog';
import { registerAndroidBackDismissal } from '../lib/androidBackDismissal';
import type { TimelineDateField } from '../types';
import {
  NOTEBOX_CLASSIFICATIONS, NOTEBOX_SORT_DIRECTIONS, NOTEBOX_SORT_FIELDS,
  type NoteboxClassification, type NoteboxSortDirection,
} from './noteboxOptions';

export interface NoteboxOptionsProps {
  classification: NoteboxClassification;
  onClassificationChange: (classification: NoteboxClassification) => void;
  includeArchived: boolean;
  onIncludeArchivedChange: (include: boolean) => void;
  includePrivate: boolean;
  onIncludePrivateChange: (include: boolean) => void;
  sortField: TimelineDateField;
  onSortFieldChange: (sortField: TimelineDateField) => void;
  sortDirection: NoteboxSortDirection;
  onSortDirectionChange: (direction: NoteboxSortDirection) => void;
}

interface NoteboxOptionsDialogProps extends NoteboxOptionsProps {
  id: string;
  onDismiss: () => void;
}

export function NoteboxOptionsDialog({
  id, onDismiss,
  classification, onClassificationChange,
  includeArchived, onIncludeArchivedChange,
  includePrivate, onIncludePrivateChange,
  sortField, onSortFieldChange, sortDirection, onSortDirectionChange,
}: NoteboxOptionsDialogProps) {
  const classificationSelect = useRef<HTMLSelectElement>(null);

  // Tauri owns system Back; listen only while the sheet is open so normal Back resumes on close.
  useEffect(() => registerAndroidBackDismissal(onDismiss), [onDismiss]);

  return (
    <Dialog
      open
      onClose={onDismiss}
      id={id}
      title="Filter and sort"
      size="sm"
      className="notebox-options"
      backdropClassName="notebox-options-backdrop"
      initialFocusRef={classificationSelect}
      actions={
        <button type="button" className="btn btn--primary notebox-options-done" onClick={onDismiss}>Done</button>
      }
    >
      <label className="notebox-options-field">
        Classification
        <select
          ref={classificationSelect}
          value={classification}
          onChange={(event) => onClassificationChange(event.target.value as NoteboxClassification)}
        >
          {Object.entries(NOTEBOX_CLASSIFICATIONS).map(([value, label]) => (
            <option key={value} value={value}>{label}</option>
          ))}
        </select>
      </label>
      <label className="notebox-options-choice">
        <input type="checkbox" checked={includeArchived} onChange={(event) => onIncludeArchivedChange(event.target.checked)} />
        Include archived
      </label>
      <label className="notebox-options-choice">
        <input type="checkbox" checked={includePrivate} onChange={(event) => onIncludePrivateChange(event.target.checked)} />
        Include private
      </label>
      <label className="notebox-options-field notebox-options-date">
        Date field
        <select value={sortField} onChange={(event) => onSortFieldChange(event.target.value as TimelineDateField)}>
          {Object.entries(NOTEBOX_SORT_FIELDS).map(([value, label]) => (
            <option key={value} value={value}>{label}</option>
          ))}
        </select>
      </label>
      <fieldset className="notebox-options-order">
        <legend>Sort order</legend>
        {Object.entries(NOTEBOX_SORT_DIRECTIONS).map(([value, label]) => (
          <label key={value} className="notebox-options-choice">
            <input
              type="radio"
              name={`${id}-sort-direction`}
              value={value}
              checked={sortDirection === value}
              onChange={() => onSortDirectionChange(value as NoteboxSortDirection)}
            />
            {label}
          </label>
        ))}
      </fieldset>
    </Dialog>
  );
}
