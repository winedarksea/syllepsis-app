// While selecting Notebox rows this header replaces the Notebox header, at the same two-row height
// so the list does not jump: the count and Done on the title row, Select all and the bulk actions
// on the action row. Phones fold the actions into one "Actions" menu; wider screens show them inline.
// Actions are disabled while one runs, so a double press cannot start a second pass.

import { Icon } from '../../components/Icon';
import { OverflowMenu, type OverflowMenuEntry } from '../../components/OverflowMenu';
import { PageHeader, PAGE_HEADER_OVERFLOW_QUERY } from '../../components/PageHeader';
import { useMediaQuery } from '../../lib/useMediaQuery';
import { COMPARED_NOTE_COUNT } from '../duplicates/comparedNotes';
import './NoteboxSelection.css';

const SELECTION_BAR_ICON_SIZE_PX = 18;

export type NoteboxBulkActionKind = 'add-category' | 'place-under-heading' | 'keep-as-reference' | 'trash';

interface NoteboxSelectionBarProps {
  selectedCount: number;
  allListedSelected: boolean;
  running: boolean;
  onSelectAll: () => void;
  onAction: (action: NoteboxBulkActionKind) => void;
  /** Compares the selected notes side by side; enabled for exactly two. */
  onCompare: () => void;
  onDone: () => void;
}

const BULK_ACTION_BUTTONS: { action: NoteboxBulkActionKind; label: string; icon: string; danger?: boolean }[] = [
  { action: 'add-category', label: 'Add category…', icon: 'label' },
  { action: 'place-under-heading', label: 'Place under heading…', icon: 'move_down' },
  { action: 'keep-as-reference', label: 'Keep as reference', icon: 'bookmark' },
  { action: 'trash', label: 'Trash', icon: 'delete', danger: true },
];

/** The count as spoken and shown: "1 selected", "2 selected", "0 selected". */
function selectionCountLabel(selectedCount: number): string {
  return selectedCount === 1 ? '1 selected' : `${selectedCount} selected`;
}

export function NoteboxSelectionBar({
  selectedCount, allListedSelected, running, onSelectAll, onAction, onCompare, onDone,
}: NoteboxSelectionBarProps) {
  const actionsAsMenu = useMediaQuery(PAGE_HEADER_OVERFLOW_QUERY);
  const actionsDisabled = selectedCount === 0 || running;
  const compareDisabled = selectedCount !== COMPARED_NOTE_COUNT || running;
  const compareHint = selectedCount === COMPARED_NOTE_COUNT ? undefined : 'Select two notes to compare them';
  const bulkMenuItems: OverflowMenuEntry[] = BULK_ACTION_BUTTONS.map(({ action, label, icon, danger }) => ({
    key: action, label, icon, danger, disabled: actionsDisabled, onSelect: () => onAction(action),
  }));
  const actionMenuItems: OverflowMenuEntry[] = [
    { key: 'compare', label: 'Compare two notes…', icon: 'compare_arrows', disabled: compareDisabled, title: compareHint, onSelect: onCompare },
    ...bulkMenuItems,
  ];

  return (
    <PageHeader
      alignToListColumn
      toolsBesideTitle
      showSearch={false}
      title={(
        // The one polite live region for the count: the header mounts when selection starts, so
        // the region exists before the first change and every later "n selected" is announced.
        <span className="notebox-selection-count" role="status" aria-live="polite" aria-atomic="true">
          {selectionCountLabel(selectedCount)}
        </span>
      )}
      secondary={(
        <div className="notebox-selection-bar" role="toolbar" aria-label="Selected notes">
          {!allListedSelected && (
            <button type="button" className="btn btn--ghost btn--sm" onClick={onSelectAll} disabled={running}>
              Select all
            </button>
          )}
          {actionsAsMenu ? (
            <OverflowMenu
              items={actionMenuItems}
              className="notebox-selection-actions-menu"
              triggerClassName="btn btn--ghost btn--sm notebox-selection-actions-trigger"
              triggerAriaLabel="Actions for the selected notes"
              triggerContent={<>Actions<Icon name="expand_more" size={SELECTION_BAR_ICON_SIZE_PX} /></>}
              menuAriaLabel="Selected notes actions"
            />
          ) : (
            <div className="notebox-selection-actions">
              <button
                type="button"
                className="btn btn--sm btn--ghost"
                disabled={compareDisabled}
                title={compareHint}
                onClick={onCompare}
              >
                <Icon name="compare_arrows" size={SELECTION_BAR_ICON_SIZE_PX} />
                Compare…
              </button>
              {BULK_ACTION_BUTTONS.map(({ action, label, icon, danger }) => (
                <button
                  key={action}
                  type="button"
                  className={`btn btn--sm ${danger ? 'btn--danger' : 'btn--ghost'}`}
                  disabled={actionsDisabled}
                  onClick={() => onAction(action)}
                >
                  <Icon name={icon} size={SELECTION_BAR_ICON_SIZE_PX} />
                  {label}
                </button>
              ))}
            </div>
          )}
        </div>
      )}
    >
      <button type="button" className="btn btn--ghost notebox-selection-done" onClick={onDone}>Done</button>
    </PageHeader>
  );
}
