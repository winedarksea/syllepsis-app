// Spreadsheet grid for table notes and for pipe tables inside a note: cell editing, row/column
// controls with undo, arrow/Tab navigation (tableGridKeyboardNavigation), and paste. A multi-cell paste fills in from the focused cell
// instead of replacing the table, so pasting a snippet into one cell can never wipe the rest of
// the data. Every cell lookup is scoped to this grid's own container: a note can hold several
// grids, and they all use the same `data-cell` coordinates. The header row is sticky and the first
// column can be pinned, so a panned cell keeps its labels, and the toolbar (TableGridToolbar, in the
// editor header on compact layouts) names the chosen cell's row and column.

import { useCallback, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { parsePastedGrid, pasteGridIntoRows } from './tableCsv';
import {
  canDeleteColumn,
  canDeleteRowAt,
  columnCellsAt,
  deleteColumnAt,
  deleteRowAt,
  gridColumnCount,
  HEADER_ROW_INDEX,
  insertColumnAt,
  insertRowAt,
} from './tableGridOperations';
import type { TableColumnChange } from './tableGridOperations';
import { cellPositionOf, clampToGrid, navigationTarget } from './tableGridKeyboardNavigation';
import type { CellPosition } from './tableGridKeyboardNavigation';
import { useTableGridDeletionUndo } from './useTableGridDeletionUndo';
import { TableGridToolbar, type DeletionPreview } from './TableGridToolbar';
import type { OverflowMenuItem } from '../components/OverflowMenu';
import { rememberedFirstColumnPin, rememberFirstColumnPin } from './tableFirstColumnPinMemory';
import { scrollCellClearOfStickyEdges } from './tableCellScroll';
import { ROW_LABEL_COLUMN_INDEX } from './tableCellContext';
import './TableGridEditor.css';

type RowsTransform = (previousRows: string[][]) => string[][];

interface TableGridEditorProps {
  /** Compact layouts portal the toolbar here. */
  controlsHost?: HTMLElement | null;
  /** Remembers "Pin first column" for this key (a table note's id) for the session. */
  columnPinMemoryKey?: string;
  rows: string[][];
  /** True when the table could not be loaded: editing would overwrite data never shown. */
  readOnly: boolean;
  /** Applies an edit and marks the note dirty. `columnChange` is set for structural column edits. */
  updateRows: (transform: RowsTransform, columnChange?: TableColumnChange) => void;
  onPasteError: (message: string) => void;
  /** `note`: a table note filling the editor. `inline`: a pipe table inside a note body, whose
   *  first row is its markdown header and so can't be deleted. */
  variant?: 'note' | 'inline';
  extraTableMenuItems?: OverflowMenuItem[];
}

function cellIsInDeletionPreview(preview: DeletionPreview | null, rowIndex: number, columnIndex: number) {
  if (!preview) return false;
  return preview.axis === 'row' ? preview.index === rowIndex : preview.index === columnIndex;
}

export function TableGridEditor({
  controlsHost, columnPinMemoryKey, rows, readOnly, updateRows, onPasteError, variant = 'note', extraTableMenuItems,
}: TableGridEditorProps) {
  const columnCount = gridColumnCount(rows);
  const headerRowIsProtected = variant === 'inline';
  const gridContainerRef = useRef<HTMLDivElement | null>(null);
  // Kept after the cell blurs: the Row and Column menus take focus, and a peek at a related note
  // must come back to the same cell. The toolbar names it and the grid marks it.
  const [focusedCell, setFocusedCell] = useState<CellPosition | null>(null);
  const [cellToFocusAfterRender, setCellToFocusAfterRender] = useState<CellPosition | null>(null);
  const activeCell = focusedCell && rows.length > 0 && columnCount > 0
    ? clampToGrid(focusedCell, rows.length, columnCount)
    : null;
  const [firstColumnPinned, setFirstColumnPinned] = useState(() => rememberedFirstColumnPin(columnPinMemoryKey));
  const toggleFirstColumnPin = () => {
    rememberFirstColumnPin(columnPinMemoryKey, !firstColumnPinned);
    setFirstColumnPinned(!firstColumnPinned);
  };

  const handleCellFocus = (cellInput: HTMLInputElement, position: CellPosition) => {
    setFocusedCell(position);
    const scrollBox = gridContainerRef.current;
    if (!scrollBox) return;
    scrollCellClearOfStickyEdges(scrollBox, cellInput, {
      // Only a table note's header row is sticky; an inline grid scrolls with the note.
      headerRow: variant === 'note' ? scrollBox.querySelector<HTMLElement>('.table-header-row') : null,
      pinnedColumnCell: firstColumnPinned
        ? scrollBox.querySelector(`[data-cell="${position.row}-${ROW_LABEL_COLUMN_INDEX}"]`)?.closest('td') ?? null
        : null,
    });
  };
  const focusCell = useCallback((position: CellPosition) => {
    gridContainerRef.current
      ?.querySelector<HTMLInputElement>(`[data-cell="${position.row}-${position.column}"]`)
      ?.focus();
  }, []);

  useEffect(() => {
    if (!cellToFocusAfterRender) return;
    focusCell(clampToGrid(cellToFocusAfterRender, rows.length, columnCount));
    setCellToFocusAfterRender(null);
  }, [cellToFocusAfterRender, columnCount, focusCell, rows.length]);

  const updateCell = useCallback((rowIndex: number, columnIndex: number, value: string) => {
    updateRows((previous) => {
      // The indices come from the render; an outside change (undo) may have shrunk the grid since.
      if (rowIndex >= previous.length || columnIndex >= (previous[rowIndex]?.length ?? 0)) return previous;
      const next = previous.map((row) => [...row]);
      next[rowIndex][columnIndex] = value;
      return next;
    });
  }, [updateRows]);

  // Native listeners, not React props: a pipe table's block stops key and clipboard events
  // natively so the surrounding Lexical editor never sees them, which also hides them from React's
  // delegated listeners above the block. Listeners on this inner container run before that stop.
  const latestGridRef = useRef({ rows, readOnly, updateRows, onPasteError });
  useEffect(() => {
    latestGridRef.current = { rows, readOnly, updateRows, onPasteError };
  });

  useEffect(() => {
    const container = gridContainerRef.current;
    if (!container) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      const from = cellPositionOf(event.target);
      if (!from) return;
      const currentRows = latestGridRef.current.rows;
      const target = navigationTarget(event, from, currentRows.length, gridColumnCount(currentRows));
      if (!target) return;
      if (event.key === 'Tab') event.preventDefault();
      focusCell(target);
    };
    const handlePaste = (event: ClipboardEvent) => {
      const { readOnly: isReadOnly, updateRows: applyUpdate, onPasteError: reportError } = latestGridRef.current;
      if (isReadOnly || !event.clipboardData) return;
      const pasted = parsePastedGrid(event.clipboardData.getData('text'));
      // Single-line text goes into the focused cell through the input's own paste.
      if (pasted.kind === 'not_grid') return;
      event.preventDefault();
      if (pasted.kind === 'invalid') {
        reportError(pasted.error);
        return;
      }
      const pastedAt = cellPositionOf(event.target);
      if (pastedAt) {
        applyUpdate((previous) => pasteGridIntoRows(previous, pasted.rows, pastedAt.row, pastedAt.column));
      } else {
        applyUpdate(() => pasted.rows);
      }
    };
    container.addEventListener('keydown', handleKeyDown);
    container.addEventListener('paste', handlePaste);
    return () => {
      container.removeEventListener('keydown', handleKeyDown);
      container.removeEventListener('paste', handlePaste);
    };
  }, [focusCell]);

  const { offerUndoForDeletedRow, offerUndoForDeletedColumn } = useTableGridDeletionUndo(rows, updateRows, readOnly);
  const [deletionPreview, setDeletionPreview] = useState<DeletionPreview | null>(null);

  // Deletes read the cells from the rendered rows (what the user saw highlighted), so the undo
  // toast restores exactly those cells.
  const deleteRow = (rowIndex: number) => {
    if (!canDeleteRowAt(rows, rowIndex, headerRowIsProtected)) return;
    const deletedCells = [...rows[rowIndex]];
    updateRows((previous) => deleteRowAt(previous, rowIndex, headerRowIsProtected));
    setDeletionPreview(null);
    offerUndoForDeletedRow(rowIndex, deletedCells);
    if (activeCell) setCellToFocusAfterRender(activeCell);
  };
  const deleteColumn = (columnIndex: number) => {
    if (!canDeleteColumn(rows) || columnIndex < 0 || columnIndex >= columnCount) return;
    const deletedCells = columnCellsAt(rows, columnIndex);
    updateRows((previous) => deleteColumnAt(previous, columnIndex), { kind: 'delete', columnIndex });
    setDeletionPreview(null);
    offerUndoForDeletedColumn(columnIndex, deletedCells);
    if (activeCell) setCellToFocusAfterRender(activeCell);
  };

  // With a cell chosen, focus lands on the new cell beside it, ready to type; appending from the
  // Table menu with none chosen leaves focus where it was.
  const insertRow = (rowIndex: number) => {
    updateRows((previous) => insertRowAt(previous, rowIndex));
    if (activeCell) setCellToFocusAfterRender({ row: rowIndex, column: activeCell.column });
  };
  const insertColumn = (columnIndex: number) => {
    updateRows((previous) => insertColumnAt(previous, columnIndex), { kind: 'insert', columnIndex });
    if (activeCell) setCellToFocusAfterRender({ row: activeCell.row, column: columnIndex });
  };
  const toolbar = (
    <TableGridToolbar
      rows={rows}
      activeCell={activeCell}
      readOnly={readOnly}
      headerRowIsProtected={headerRowIsProtected}
      firstColumnPinned={firstColumnPinned}
      onToggleFirstColumnPin={toggleFirstColumnPin}
      onInsertRow={insertRow}
      onInsertColumn={insertColumn}
      onDeleteRow={deleteRow}
      onDeleteColumn={deleteColumn}
      onPreviewDeletion={setDeletionPreview}
      extraTableMenuItems={extraTableMenuItems}
    />
  );

  return (
    <div className={`table-editor-area table-editor-area--${variant}${firstColumnPinned ? ' table-editor-area--first-column-pinned' : ''}`}>
      {controlsHost ? createPortal(toolbar, controlsHost) : toolbar}
      <div className="table-editor-scroll" ref={gridContainerRef}>
        <table className="table-grid">
          <tbody>
            {rows.map((row, rowIndex) => (
              <tr key={rowIndex} className={rowIndex === HEADER_ROW_INDEX ? 'table-header-row' : ''}>
                {row.map((cell, columnIndex) => (
                  <td
                    key={columnIndex}
                    className={[
                      'table-grid-cell',
                      cellIsInDeletionPreview(deletionPreview, rowIndex, columnIndex) ? 'table-grid-cell--deletion-preview' : '',
                      activeCell?.row === rowIndex && activeCell.column === columnIndex ? 'table-grid-cell--active' : '',
                    ].filter(Boolean).join(' ')}
                  >
                    <input
                      className="table-cell-input"
                      value={cell}
                      readOnly={readOnly}
                      data-cell={`${rowIndex}-${columnIndex}`}
                      aria-label={`Row ${rowIndex + 1}, column ${columnIndex + 1}`}
                      onFocus={(event) => handleCellFocus(event.currentTarget, { row: rowIndex, column: columnIndex })}
                      onChange={(event) => updateCell(rowIndex, columnIndex, event.target.value)}
                    />
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
