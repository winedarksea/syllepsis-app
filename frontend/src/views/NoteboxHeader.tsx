// Notebox header on the shared PageHeader: title, Search and the shared New note menu (same choices
// as the sidebar's, labelled "New" here) on the first row; scope with its count ("Recent 1,572"),
// sort, Filters (an icon with a badge) and Select on the second. Every control keeps its slot while
// the list loads, so the header never changes height under the reader.

import { useId } from 'react';
import { FiltersButton } from '../components/FiltersButton';
import { Icon } from '../components/Icon';
import { ListSortMenu } from '../components/ListSortMenu';
import { OverflowMenu, type OverflowMenuRadioItem } from '../components/OverflowMenu';
import { PageHeader } from '../components/PageHeader';
import { NewNoteMenu } from '../components/NewNoteMenu';
import { createNewDrawing, createNewNoteOfType, importImageAsNewNote } from '../lib/newNoteActions';
import type { ListSortOrder } from '../lib/listSortOrder';
import type { NoteboxOftenOpenedSummary } from '../types';
import { NoteboxOptionsDialog } from './NoteboxOptionsDialog';
import {
  NOTEBOX_SCOPES, activeNoteboxFilterCount, type NoteboxFilters, type NoteboxScope,
} from './noteboxOptions';
import './NoteboxHeader.css';

const HEADER_BUTTON_ICON_SIZE = 18;
const HEADER_ICON_BUTTON_ICON_SIZE = 20;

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
  onStartSelecting: () => void;
  /** Select stays in place but is disabled until the list can be selected from. */
  selectAvailable: boolean;
  /** Orphans in the current scope (the Filters option's count); null until read. */
  orphanCount: number | null;
  /** The threshold behind "Often opened on this device"; null until read. */
  oftenOpenedRule: NoteboxOftenOpenedSummary | null;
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
          {shownNoteCount !== null && <span className="notebox-scope-count">{shownNoteCount.toLocaleString()}</span>}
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
  selectAvailable, orphanCount, oftenOpenedRule, filtersOpen, onFiltersOpenChange,
}: NoteboxHeaderProps) {
  const filtersDialogId = useId();
  const closeFilters = () => onFiltersOpenChange(false);
  const activeFilterCount = activeNoteboxFilterCount(filters);

  return (
    <div className="notebox-header">
      <PageHeader
        alignToListColumn
        toolsBesideTitle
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
            <FiltersButton
              activeCount={activeFilterCount}
              expanded={filtersOpen}
              controlsId={filtersDialogId}
              onOpen={() => onFiltersOpenChange(true)}
            />
            <button
              type="button"
              className="btn btn--ghost btn--icon notebox-select-trigger"
              aria-label="Select"
              title="Select notes"
              disabled={!selectAvailable}
              onClick={onStartSelecting}
            >
              <Icon name="check_box" size={HEADER_ICON_BUTTON_ICON_SIZE} />
            </button>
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
          oftenOpenedRule={oftenOpenedRule}
        />
      )}
    </div>
  );
}
