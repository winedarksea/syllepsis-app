// Notebox header on the shared PageHeader: title and the shared New note menu (same choices as the
// sidebar's) on the first row; scope ("To place · 7"), sort, "Filters (n)" and "Select" on the second.

import { useId } from 'react';
import { Icon } from '../components/Icon';
import { ListSortMenu } from '../components/ListSortMenu';
import { OverflowMenu, type OverflowMenuRadioItem } from '../components/OverflowMenu';
import { PageHeader } from '../components/PageHeader';
import { NewNoteMenu } from '../components/NewNoteMenu';
import { createNewDrawing, createNewNoteOfType, importImageAsNewNote } from '../lib/newNoteActions';
import type { ListSortOrder } from '../lib/listSortOrder';
import { NoteboxOptionsDialog } from './NoteboxOptionsDialog';
import {
  NOTEBOX_SCOPES, activeNoteboxFilterCount, type NoteboxFilters, type NoteboxScope,
} from './noteboxOptions';
import './NoteboxHeader.css';

const HEADER_BUTTON_ICON_SIZE = 18;

interface NoteboxHeaderProps {
  scope: NoteboxScope;
  /** Scopes the menu offers, in menu order (This import only once the book has an import). */
  availableScopes: readonly NoteboxScope[];
  onScopeChange: (scope: NoteboxScope) => void;
  /** Notes shown for the current scope and filters; null while the first load runs. */
  shownNoteCount: number | null;
  sortOrder: ListSortOrder;
  onSortOrderChange: (order: ListSortOrder) => void;
  filters: NoteboxFilters;
  onFiltersChange: (filters: NoteboxFilters) => void;
  /** Shows "Select" (multi-select) when given. */
  onStartSelecting?: () => void;
  /** Orphans in the current scope (the Filters option's count); null until read. */
  orphanCount: number | null;
  /** The Filters sheet is open; the list reads the orphan count only while it is. */
  filtersOpen: boolean;
  onFiltersOpenChange: (open: boolean) => void;
}


function NoteboxScopeMenu({
  scope, availableScopes, onScopeChange, shownNoteCount,
}: Pick<NoteboxHeaderProps, 'scope' | 'availableScopes' | 'onScopeChange' | 'shownNoteCount'>) {
  const scopeItems: OverflowMenuRadioItem[] = availableScopes
    .map((value) => ({
      type: 'radio',
      key: value,
      label: NOTEBOX_SCOPES[value],
      checked: value === scope,
      onSelect: () => { if (value !== scope) onScopeChange(value); },
    }));
  const scopeLabel = NOTEBOX_SCOPES[scope];
  const accessibleLabel = shownNoteCount === null
    ? `Showing: ${scopeLabel}`
    : `Showing: ${scopeLabel}, ${shownNoteCount} ${shownNoteCount === 1 ? 'note' : 'notes'}`;
  return (
    <OverflowMenu
      items={scopeItems}
      className="notebox-scope"
      triggerClassName="btn btn--ghost btn--sm notebox-scope-trigger"
      triggerAriaLabel={accessibleLabel}
      triggerTitle={accessibleLabel}
      triggerContent={(
        <>
          <span className="notebox-scope-label">{scopeLabel}</span>
          {shownNoteCount !== null && <span className="notebox-scope-count">· {shownNoteCount}</span>}
          <Icon name="expand_more" size={HEADER_BUTTON_ICON_SIZE} />
        </>
      )}
      menuAriaLabel="Which notes to show"
      align="start"
    />
  );
}

export function NoteboxHeader({
  scope, availableScopes, onScopeChange, shownNoteCount, sortOrder, onSortOrderChange, filters, onFiltersChange, onStartSelecting,
  orphanCount, filtersOpen, onFiltersOpenChange,
}: NoteboxHeaderProps) {
  const filtersDialogId = useId();
  const closeFilters = () => onFiltersOpenChange(false);
  const activeFilterCount = activeNoteboxFilterCount(filters);
  const filtersLabel = activeFilterCount === 0 ? 'Filters' : `Filters (${activeFilterCount})`;

  return (
    <div className="notebox-header">
      <PageHeader
        alignToListColumn
        title="Notebox"
        secondary={(
          <>
            <NoteboxScopeMenu
              scope={scope}
              availableScopes={availableScopes}
              onScopeChange={onScopeChange}
              shownNoteCount={shownNoteCount}
            />
            <ListSortMenu
              order={sortOrder}
              onChange={onSortOrderChange}
              ariaLabel="Sort the Notebox"
            />
            <button
              type="button"
              className="btn btn--ghost btn--sm notebox-filters-trigger"
              aria-haspopup="dialog"
              aria-expanded={filtersOpen}
              aria-controls={filtersOpen ? filtersDialogId : undefined}
              onClick={(event) => {
                event.currentTarget.focus({ preventScroll: true });
                onFiltersOpenChange(true);
              }}
            >
              <Icon name="tune" size={HEADER_BUTTON_ICON_SIZE} />
              {filtersLabel}
            </button>
            {onStartSelecting && (
              <button
                type="button"
                className="btn btn--ghost btn--sm notebox-select-trigger"
                aria-label="Select"
                title="Select notes"
                onClick={onStartSelecting}
              >
                <Icon name="check_box" size={HEADER_BUTTON_ICON_SIZE} />
                <span className="notebox-select-label">Select</span>
              </button>
            )}
          </>
        )}
      >
        <NewNoteMenu
          placement="header"
          onCreateNote={createNewNoteOfType}
          onNewDrawing={createNewDrawing}
          onImportImage={importImageAsNewNote}
        />
      </PageHeader>
      {filtersOpen && (
        <NoteboxOptionsDialog
          id={filtersDialogId}
          filters={filters}
          onFiltersChange={onFiltersChange}
          onDismiss={closeFilters}
          orphanCount={orphanCount}
        />
      )}
    </div>
  );
}
