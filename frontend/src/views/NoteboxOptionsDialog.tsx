import { onBackButtonPress } from '@tauri-apps/api/app';
import { isTauri, type PluginListener } from '@tauri-apps/api/core';
import { useEffect, useRef } from 'react';
import { createPortal } from 'react-dom';
import { useModalDialog } from '../components/useModalDialog';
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
  const dialog = useRef<HTMLDivElement>(null);
  const classificationSelect = useRef<HTMLSelectElement>(null);
  useModalDialog(dialog, onDismiss);

  useEffect(() => {
    classificationSelect.current?.focus({ preventScroll: true });
  }, []);

  useEffect(() => {
    if (!isTauri() || !/Android/i.test(navigator.userAgent)) return;

    // Tauri owns system Back. Listen only while the sheet is open so normal Back resumes on close.
    let active = true;
    let listener: PluginListener | undefined;
    const reportBackListenerError = (error: unknown) => console.warn('Notebox Android Back listener:', error);
    void onBackButtonPress(() => { if (active) onDismiss(); })
      .then((subscription) => {
        if (!active) return subscription.unregister();
        listener = subscription;
      })
      .catch(reportBackListenerError);

    return () => {
      active = false;
      void listener?.unregister().catch(reportBackListenerError);
    };
  }, [onDismiss]);

  return createPortal(
    <div
      className="notebox-options-backdrop"
      role="presentation"
      onClick={(event) => { if (event.target === event.currentTarget) onDismiss(); }}
      onKeyDown={(event) => event.stopPropagation()}
    >
      <div
        className="notebox-options"
        ref={dialog}
        id={id}
        role="dialog"
        aria-modal="true"
        aria-labelledby={`${id}-title`}
        tabIndex={-1}
      >
        <h3 id={`${id}-title`}>Filter and sort</h3>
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
        <button type="button" className="btn btn--primary notebox-options-done" onClick={onDismiss}>Done</button>
      </div>
    </div>,
    document.body,
  );
}
