// Notebox header on the shared PageHeader: title and a labelled "New note" button on the first row;
// scope ("To place · 7"), sort, "Filters (n)" and "Select" on the second.

import { useCallback, useId, useState } from 'react';
import { Icon } from '../components/Icon';
import { ListSortMenu } from '../components/ListSortMenu';
import { OverflowMenu, type OverflowMenuRadioItem } from '../components/OverflowMenu';
import { PageHeader } from '../components/PageHeader';
import { registerAndroidBackDismissal } from '../lib/androidBackDismissal';
import { APP_SHORTCUTS, labelWithShortcut } from '../lib/appShortcuts';
import type { ListSortOrder } from '../lib/listSortOrder';
import { createNoteFromNotebox } from './createNoteFromNotebox';
import { NoteboxOptionsDialog } from './NoteboxOptionsDialog';
import {
  NOTEBOX_SCOPES, activeNoteboxFilterCount, type NoteboxFilters, type NoteboxScope,
} from './noteboxOptions';
import './NoteboxHeader.css';

const HEADER_BUTTON_ICON_SIZE = 18;

interface NoteboxHeaderProps {
  scope: NoteboxScope;
  onScopeChange: (scope: NoteboxScope) => void;
  /** Notes shown for the current scope and filters; null while the first load runs. */
  shownNoteCount: number | null;
  sortOrder: ListSortOrder;
  onSortOrderChange: (order: ListSortOrder) => void;
  filters: NoteboxFilters;
  onFiltersChange: (filters: NoteboxFilters) => void;
  /** Shows "Select" (multi-select) when given. */
  onStartSelecting?: () => void;
}


function NoteboxScopeMenu({ scope, onScopeChange, shownNoteCount }: Pick<NoteboxHeaderProps, 'scope' | 'onScopeChange' | 'shownNoteCount'>) {
  const scopeItems: OverflowMenuRadioItem[] = (Object.entries(NOTEBOX_SCOPES) as [NoteboxScope, string][])
    .map(([value, label]) => ({
      type: 'radio',
      key: value,
      label,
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
      registerDismissal={registerAndroidBackDismissal}
    />
  );
}

export function NoteboxHeader({
  scope, onScopeChange, shownNoteCount, sortOrder, onSortOrderChange, filters, onFiltersChange, onStartSelecting,
}: NoteboxHeaderProps) {
  const [filtersOpen, setFiltersOpen] = useState(false);
  const filtersDialogId = useId();
  const closeFilters = useCallback(() => setFiltersOpen(false), []);
  const activeFilterCount = activeNoteboxFilterCount(filters);
  const filtersLabel = activeFilterCount === 0 ? 'Filters' : `Filters (${activeFilterCount})`;

  return (
    <div className="notebox-header">
      <PageHeader
        title="Notebox"
        secondary={(
          <>
            <NoteboxScopeMenu scope={scope} onScopeChange={onScopeChange} shownNoteCount={shownNoteCount} />
            <ListSortMenu
              order={sortOrder}
              onChange={onSortOrderChange}
              ariaLabel="Sort the Notebox"
              registerDismissal={registerAndroidBackDismissal}
            />
            <button
              type="button"
              className="btn btn--ghost btn--sm notebox-filters-trigger"
              aria-haspopup="dialog"
              aria-expanded={filtersOpen}
              aria-controls={filtersOpen ? filtersDialogId : undefined}
              onClick={(event) => {
                event.currentTarget.focus({ preventScroll: true });
                setFiltersOpen(true);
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
        <button
          type="button"
          className="btn btn--primary notebox-new-note"
          title={labelWithShortcut('New note', APP_SHORTCUTS.newNote.id)}
          onClick={createNoteFromNotebox}
        >
          <Icon name="add" size={HEADER_BUTTON_ICON_SIZE} />
          New note
        </button>
      </PageHeader>
      {filtersOpen && (
        <NoteboxOptionsDialog
          id={filtersDialogId}
          filters={filters}
          onFiltersChange={onFiltersChange}
          onDismiss={closeFilters}
        />
      )}
    </div>
  );
}
