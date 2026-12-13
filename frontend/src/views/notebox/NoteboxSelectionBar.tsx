// The bar shown while selecting Notebox rows: the count, select all, and the four bulk actions.
// Actions are disabled while one runs, so a double press cannot start a second pass.

import { Icon } from '../../components/Icon';
import './NoteboxSelection.css';

const SELECTION_BAR_ICON_SIZE_PX = 18;

export type NoteboxBulkActionKind = 'add-category' | 'place-under-heading' | 'keep-as-reference' | 'trash';

interface NoteboxSelectionBarProps {
  selectedCount: number;
  allListedSelected: boolean;
  running: boolean;
  onSelectAll: () => void;
  onAction: (action: NoteboxBulkActionKind) => void;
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
  selectedCount, allListedSelected, running, onSelectAll, onAction, onDone,
}: NoteboxSelectionBarProps) {
  const nothingSelected = selectedCount === 0;
  return (
    <div className="notebox-selection-bar" role="toolbar" aria-label="Selected notes">
      {/* The one polite live region for the count: the bar mounts when selection starts, so the
          region exists before the first change and every later "n selected" is announced. */}
      <span className="notebox-selection-count" role="status" aria-live="polite" aria-atomic="true">
        {selectionCountLabel(selectedCount)}
      </span>
      {!allListedSelected && (
        <button type="button" className="btn btn--ghost btn--sm" onClick={onSelectAll} disabled={running}>
          Select all
        </button>
      )}
      <div className="notebox-selection-actions">
        {BULK_ACTION_BUTTONS.map(({ action, label, icon, danger }) => (
          <button
            key={action}
            type="button"
            className={`btn btn--sm ${danger ? 'btn--danger' : 'btn--ghost'}`}
            disabled={nothingSelected || running}
            onClick={() => onAction(action)}
          >
            <Icon name={icon} size={SELECTION_BAR_ICON_SIZE_PX} />
            {label}
          </button>
        ))}
      </div>
      <button type="button" className="btn btn--sm btn--ghost notebox-selection-done" onClick={onDone}>Done</button>
    </div>
  );
}
