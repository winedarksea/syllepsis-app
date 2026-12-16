// The one line above a table grid, for table notes and for tables inside a note. With no cell
// chosen: the Table menu, and "Row" / "Column" buttons that append at the end. With a cell chosen:
// the Table menu, the cell's name ("Plum · Count"), and Row and Column menus that act at it. Every
// delete names what it removes, and highlights it in the grid while its item has the pointer or
// focus.

import { Icon } from '../components/Icon';
import { OverflowMenu, type OverflowMenuAnyEntry, type OverflowMenuItem } from '../components/OverflowMenu';
import { tableCellContext, TABLE_CELL_CONTEXT_SEPARATOR } from './tableCellContext';
import type { CellPosition } from './tableGridKeyboardNavigation';
import { canDeleteColumn, canDeleteRow, canDeleteRowAt, gridColumnCount, HEADER_ROW_INDEX } from './tableGridOperations';

const TOOLBAR_ICON_SIZE = 16;
/** Names in menu labels are cut here; the highlighted cells show the rest. */
const MENU_NAME_MAX_CHARACTERS = 24;

/** The row or column a delete item would remove. */
export interface DeletionPreview { axis: 'row' | 'column'; index: number }

export interface TableGridToolbarProps {
  rows: string[][];
  activeCell: CellPosition | null;
  readOnly: boolean;
  headerRowIsProtected: boolean;
  firstColumnPinned: boolean;
  onToggleFirstColumnPin: () => void;
  onInsertRow: (rowIndex: number) => void;
  onInsertColumn: (columnIndex: number) => void;
  onDeleteRow: (rowIndex: number) => void;
  onDeleteColumn: (columnIndex: number) => void;
  onPreviewDeletion: (preview: DeletionPreview | null) => void;
  /** Further Table menu items from the grid's owner (a pipe table's "Edit as Markdown"). */
  extraTableMenuItems?: OverflowMenuItem[];
}

function shortName(name: string): string {
  return name.length > MENU_NAME_MAX_CHARACTERS ? `${name.slice(0, MENU_NAME_MAX_CHARACTERS).trimEnd()}…` : name;
}

export function TableGridToolbar({
  rows, activeCell, readOnly, headerRowIsProtected, firstColumnPinned, onToggleFirstColumnPin,
  onInsertRow, onInsertColumn, onDeleteRow, onDeleteColumn, onPreviewDeletion, extraTableMenuItems = [],
}: TableGridToolbarProps) {
  const columnCount = gridColumnCount(rows);
  const rowName = (row: number) => shortName(tableCellContext(rows, { row, column: 0 }).rowLabel);
  const columnName = (column: number) => shortName(tableCellContext(rows, { row: HEADER_ROW_INDEX, column }).columnLabel);

  const deleteRowItem = (rowIndex: number, label: string): OverflowMenuItem => {
    const headerKept = headerRowIsProtected && rowIndex === HEADER_ROW_INDEX;
    const allowed = !readOnly && canDeleteRowAt(rows, rowIndex, headerRowIsProtected);
    return {
      key: 'delete-row',
      label: headerKept ? 'The header row cannot be deleted' : label,
      danger: true,
      disabled: !allowed,
      onSelect: () => onDeleteRow(rowIndex),
      onHighlightChange: (highlighted) => onPreviewDeletion(highlighted ? { axis: 'row', index: rowIndex } : null),
    };
  };
  const deleteColumnItem = (columnIndex: number, label: string): OverflowMenuItem => ({
    key: 'delete-column',
    label,
    danger: true,
    disabled: readOnly || !canDeleteColumn(rows),
    onSelect: () => onDeleteColumn(columnIndex),
    onHighlightChange: (highlighted) => onPreviewDeletion(highlighted ? { axis: 'column', index: columnIndex } : null),
  });

  const lastRowIndex = rows.length - 1;
  const lastColumnIndex = columnCount - 1;
  const tableItems: OverflowMenuAnyEntry[] = [
    { key: 'append-row', label: 'Add row at the end', disabled: readOnly, onSelect: () => onInsertRow(rows.length) },
    { key: 'append-column', label: 'Add column at the end', disabled: readOnly, onSelect: () => onInsertColumn(columnCount) },
    { type: 'separator', key: 'before-delete' },
    { ...deleteRowItem(lastRowIndex, `Delete last row “${rowName(lastRowIndex)}”`), disabled: readOnly || !canDeleteRow(rows) || !canDeleteRowAt(rows, lastRowIndex, headerRowIsProtected) },
    deleteColumnItem(lastColumnIndex, `Delete last column “${columnName(lastColumnIndex)}”`),
    { type: 'separator', key: 'before-view' },
    { key: 'pin', label: firstColumnPinned ? 'Unpin first column' : 'Pin first column', onSelect: onToggleFirstColumnPin },
    ...extraTableMenuItems,
  ];
  const menu = (label: string, items: OverflowMenuAnyEntry[], align: 'start' | 'end') => (
    <OverflowMenu
      items={items}
      align={align}
      portalled
      triggerAriaLabel={label}
      triggerClassName="btn btn--ghost btn--sm table-toolbar__button"
      triggerContent={<>{label}<Icon name="expand_more" size={TOOLBAR_ICON_SIZE} /></>}
      menuAriaLabel={`${label} actions`}
    />
  );

  return (
    <div
      className="table-toolbar"
      role="group"
      aria-label="Table editing tools"
      // Keeps focus (and a phone's keyboard) on the cell the tools act at.
      onMouseDown={(event) => event.preventDefault()}
    >
      {menu('Table', tableItems, 'start')}
      {activeCell ? (
        <>
          <span className="table-toolbar__cell" data-testid="table-cell-context-line">
            {rowName(activeCell.row)}{TABLE_CELL_CONTEXT_SEPARATOR}{columnName(activeCell.column)}
          </span>
          {menu('Row', [
            { key: 'insert-above', label: 'Insert row above', disabled: readOnly || (headerRowIsProtected && activeCell.row === HEADER_ROW_INDEX), onSelect: () => onInsertRow(activeCell.row) },
            { key: 'insert-below', label: 'Insert row below', disabled: readOnly, onSelect: () => onInsertRow(activeCell.row + 1) },
            { type: 'separator', key: 'before-delete' },
            deleteRowItem(activeCell.row, `Delete row “${rowName(activeCell.row)}”`),
          ], 'end')}
          {menu('Column', [
            { key: 'insert-left', label: 'Insert column left', disabled: readOnly, onSelect: () => onInsertColumn(activeCell.column) },
            { key: 'insert-right', label: 'Insert column right', disabled: readOnly, onSelect: () => onInsertColumn(activeCell.column + 1) },
            { type: 'separator', key: 'before-delete' },
            deleteColumnItem(activeCell.column, `Delete column “${columnName(activeCell.column)}”`),
          ], 'end')}
        </>
      ) : (
        <>
          <span className="table-toolbar__cell" />
          <button type="button" className="btn btn--ghost btn--sm table-toolbar__button" aria-label="Add row" disabled={readOnly} onClick={() => onInsertRow(rows.length)}>
            <Icon name="add" size={TOOLBAR_ICON_SIZE} />Row
          </button>
          <button type="button" className="btn btn--ghost btn--sm table-toolbar__button" aria-label="Add column" disabled={readOnly} onClick={() => onInsertColumn(columnCount)}>
            <Icon name="add" size={TOOLBAR_ICON_SIZE} />Column
          </button>
        </>
      )}
    </div>
  );
}
