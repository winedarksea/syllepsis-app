import { useEffect, useId, useRef, useState } from 'react';
import { Icon } from '../components/Icon';
import { PageHeader } from '../components/PageHeader';
import type { ClassificationKind, TimelineDateField } from '../types';
import './NoteboxHeader.css';

export type NoteboxScope = 'unsorted' | 'all' | 'uncategorized';
export type NoteboxClassification = ClassificationKind | 'all';
export type NoteboxSortDirection = 'desc' | 'asc';

const SCOPES: Record<NoteboxScope, string> = {
  unsorted: 'Unsorted',
  all: 'All notes',
  uncategorized: 'Uncategorized',
};

const SORT_FIELDS: Record<TimelineDateField, string> = {
  created: 'Created',
  updated: 'Updated',
  scheduled: 'Scheduled',
  started: 'Started',
  due: 'Due',
  completed: 'Completed',
};

const SORT_DIRECTIONS: Record<NoteboxSortDirection, string> = {
  desc: 'Latest first',
  asc: 'Earliest first',
};

interface NoteboxHeaderProps {
  scope: NoteboxScope;
  onScopeChange: (scope: NoteboxScope) => void;
  classification: NoteboxClassification;
  classificationLabels: Readonly<Record<NoteboxClassification, string>>;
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

export function NoteboxHeader({
  scope, onScopeChange,
  classification, classificationLabels, onClassificationChange,
  includeArchived, onIncludeArchivedChange, includePrivate, onIncludePrivateChange,
  sortField, onSortFieldChange, sortDirection, onSortDirectionChange,
}: NoteboxHeaderProps) {
  const [openPanel, setOpenPanel] = useState<'filter' | 'sort' | null>(null);
  const controlsId = useId();
  const filterTrigger = useRef<HTMLButtonElement>(null);
  const sortTrigger = useRef<HTMLButtonElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const activeFilterCount = Number(classification !== 'all') + Number(includeArchived) + Number(includePrivate);

  useEffect(() => {
    if (!openPanel) return;
    const panel = panelRef.current;
    if (!panel) return;
    const trigger = (openPanel === 'filter' ? filterTrigger : sortTrigger).current;
    const notebox = panel.closest('.uq-root');
    const header = panel.closest('.page-header');

    // The controls can wrap onto another row, so measure from the panel's actual anchor.
    function fitPanel() {
      if (!panel || !notebox) return;
      const availableHeight = notebox.getBoundingClientRect().bottom - panel.getBoundingClientRect().top;
      panel.style.setProperty('--notebox-panel-available-height', `${Math.max(0, availableHeight)}px`);
    }

    fitPanel();
    const resizeObserver = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(fitPanel);
    if (notebox) resizeObserver?.observe(notebox);
    if (header) resizeObserver?.observe(header);
    panel.querySelector('select')?.focus({ preventScroll: true });

    function dismissOutside(event: Event) {
      if (event.target instanceof Node && !panel?.contains(event.target) && !trigger?.contains(event.target)) {
        setOpenPanel(null);
      }
    }

    function dismissWithEscape(event: KeyboardEvent) {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      event.preventDefault();
      setOpenPanel(null);
      trigger?.focus({ preventScroll: true });
    }

    document.addEventListener('pointerdown', dismissOutside);
    document.addEventListener('focusin', dismissOutside);
    document.addEventListener('keydown', dismissWithEscape);
    return () => {
      resizeObserver?.disconnect();
      document.removeEventListener('pointerdown', dismissOutside);
      document.removeEventListener('focusin', dismissOutside);
      document.removeEventListener('keydown', dismissWithEscape);
    };
  }, [openPanel]);

  return (
    <PageHeader title="Notebox">
      <div className="notebox-toolbar">
        <div className="notebox-scope" role="radiogroup" aria-label="Note scope">
          {Object.entries(SCOPES).map(([value, label]) => (
            <label key={value} className="notebox-scope-option">
              <input
                type="radio"
                name={`${controlsId}-scope`}
                value={value}
                checked={scope === value}
                onChange={() => onScopeChange(value as NoteboxScope)}
              />
              <span className="notebox-scope-label">
                {scope === value && <Icon name="check" size={16} />}
                {label}
              </span>
            </label>
          ))}
        </div>
        <div className="notebox-utilities">
          <button
            type="button"
            ref={filterTrigger}
            className={`notebox-utility${activeFilterCount > 0 ? ' is-active' : ''}`}
            aria-expanded={openPanel === 'filter'}
            aria-controls={openPanel === 'filter' ? `${controlsId}-filter` : undefined}
            onClick={() => setOpenPanel((current) => current === 'filter' ? null : 'filter')}
          >
            <Icon name="filter_list" size={18} />
            <span>Filter{activeFilterCount > 0 ? ` · ${activeFilterCount}` : ''}</span>
          </button>
          {openPanel === 'filter' && (
            <div ref={panelRef} id={`${controlsId}-filter`} className="notebox-panel" role="group" aria-label="Filters">
              <label className="notebox-field">
                <span>Classification</span>
                <select value={classification} onChange={(event) => onClassificationChange(event.target.value as NoteboxClassification)}>
                  {Object.entries(classificationLabels).map(([value, label]) => (
                    <option key={value} value={value}>{label}</option>
                  ))}
                </select>
              </label>
              <label className="notebox-panel-option">
                <input type="checkbox" checked={includeArchived} onChange={(event) => onIncludeArchivedChange(event.target.checked)} />
                Include archived
              </label>
              <label className="notebox-panel-option">
                <input type="checkbox" checked={includePrivate} onChange={(event) => onIncludePrivateChange(event.target.checked)} />
                Include private
              </label>
            </div>
          )}
          <button
            type="button"
            ref={sortTrigger}
            className="notebox-utility"
            aria-expanded={openPanel === 'sort'}
            aria-controls={openPanel === 'sort' ? `${controlsId}-sort` : undefined}
            onClick={() => setOpenPanel((current) => current === 'sort' ? null : 'sort')}
          >
            <span>Sort · {SORT_FIELDS[sortField]}</span>
            <Icon name="expand_more" size={18} />
          </button>
          {openPanel === 'sort' && (
            <div ref={panelRef} id={`${controlsId}-sort`} className="notebox-panel" role="group" aria-label="Sort notes">
              <label className="notebox-field">
                <span>Date field</span>
                <select value={sortField} onChange={(event) => onSortFieldChange(event.target.value as TimelineDateField)}>
                  {Object.entries(SORT_FIELDS).map(([value, label]) => (
                    <option key={value} value={value}>{label}</option>
                  ))}
                </select>
              </label>
              <fieldset className="notebox-sort-order">
                <legend>Sort order</legend>
                {Object.entries(SORT_DIRECTIONS).map(([value, label]) => (
                  <label key={value} className="notebox-panel-option">
                    <input
                      type="radio"
                      name={`${controlsId}-sort-direction`}
                      value={value}
                      checked={sortDirection === value}
                      onChange={() => onSortDirectionChange(value as NoteboxSortDirection)}
                    />
                    {label}
                  </label>
                ))}
              </fieldset>
            </div>
          )}
        </div>
      </div>
    </PageHeader>
  );
}
