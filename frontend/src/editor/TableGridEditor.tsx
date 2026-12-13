// Spreadsheet grid for table notes and for pipe tables inside a note: cell editing, row/column
// controls with undo, arrow/Tab navigation (tableGridKeyboardNavigation), and paste. A multi-cell paste fills in from the focused cell
// instead of replacing the table, so pasting a snippet into one cell can never wipe the rest of
// the data. Every cell lookup is scoped to this grid's own container: a note can hold several
// grids, and they all use the same `data-cell` coordinates. The header row is sticky and the first
// column can be pinned, so a panned cell keeps its labels; on compact layouts (`controlsHost`) the
// tools give way to a context line naming the focused cell's row and column.

import { useCallback, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { parsePastedGrid, pasteGridIntoRows } from './tableCsv';
import {
  canDeleteColumn,
  canDeleteRow,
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
import { TableCellContextBar } from './TableCellContextBar';
import { rememberedFirstColumnPin, rememberFirstColumnPin } from './tableFirstColumnPinMemory';
import { scrollCellClearOfStickyEdges } from './tableCellScroll';
import { ROW_LABEL_COLUMN_INDEX } from './tableCellContext';
import './TableGridEditor.css';

type RowsTransform = (previousRows: string[][]) => string[][];

/** The row or column a delete button would remove, highlighted while the button is hovered or
 *  focused so the user sees which cells go before pressing it. */
interface DeletionPreview { axis: 'row' | 'column'; index: number }

interface TableGridEditorProps {
  /** Compact layouts portal the tools here, and swap them for the cell context line on focus. */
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
}

function cellIsInDeletionPreview(preview: DeletionPreview | null, rowIndex: number, columnIndex: number) {
  if (!preview) return false;
  return preview.axis === 'row' ? preview.index === rowIndex : preview.index === columnIndex;
}

export function TableGridEditor({
  controlsHost, columnPinMemoryKey, rows, readOnly, updateRows, onPasteError, variant = 'note',
}: TableGridEditorProps) {
  const columnCount = gridColumnCount(rows);
  const headerRowIsProtected = variant === 'inline';
  const gridContainerRef = useRef<HTMLDivElement | null>(null);
  // Kept after the cell blurs: clicking a row/column button moves focus off the cell.
  const [focusedCell, setFocusedCell] = useState<CellPosition | null>(null);
  const [cellToFocusAfterRender, setCellToFocusAfterRender] = useState<CellPosition | null>(null);
  const activeCell = focusedCell && rows.length > 0 && columnCount > 0
    ? clampToGrid(focusedCell, rows.length, columnCount)
    : null;
  // Unlike focusedCell, false once focus leaves the grid; drives the compact context line.
  const [cellHasFocus, setCellHasFocus] = useState(false);
  const [tableToolsRequested, setTableToolsRequested] = useState(false);
  const [firstColumnPinned, setFirstColumnPinned] = useState(() => rememberedFirstColumnPin(columnPinMemoryKey));
  const toggleFirstColumnPin = () => {
    rememberFirstColumnPin(columnPinMemoryKey, !firstColumnPinned);
    setFirstColumnPinned(!firstColumnPinned);
  };

  const handleCellFocus = (cellInput: HTMLInputElement, position: CellPosition) => {
    if (focusedCell?.row !== position.row || focusedCell?.column !== position.column) setTableToolsRequested(false);
    setFocusedCell(position);
    setCellHasFocus(true);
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
  const handleCellBlur = (event: React.FocusEvent) => {
    if (cellPositionOf(event.relatedTarget)) return;
    setCellHasFocus(false);
    setTableToolsRequested(false);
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
  };
  const deleteColumn = (columnIndex: number) => {
    if (!canDeleteColumn(rows) || columnIndex < 0 || columnIndex >= columnCount) return;
    const deletedCells = columnCellsAt(rows, columnIndex);
    updateRows((previous) => deleteColumnAt(previous, columnIndex), { kind: 'delete', columnIndex });
    setDeletionPreview(null);
    offerUndoForDeletedColumn(columnIndex, deletedCells);
  };

  const insertRowBelowActiveCell = () => {
    if (!activeCell) return;
    updateRows((previous) => insertRowAt(previous, activeCell.row + 1));
    setCellToFocusAfterRender({ row: activeCell.row + 1, column: activeCell.column });
  };
  const deleteActiveRow = () => {
    if (!activeCell) return;
    deleteRow(activeCell.row);
    setCellToFocusAfterRender(activeCell);
  };
  const insertColumnRightOfActiveCell = () => {
    if (!activeCell) return;
    const columnIndex = activeCell.column + 1;
    updateRows((previous) => insertColumnAt(previous, columnIndex), { kind: 'insert', columnIndex });
    setCellToFocusAfterRender({ row: activeCell.row, column: columnIndex });
  };
  const deleteActiveColumn = () => {
    if (!activeCell) return;
    deleteColumn(activeCell.column);
    setCellToFocusAfterRender(activeCell);
  };
  // Keeps focus (and a phone's keyboard) on the cell while an at-cell button is pressed.
  const keepCellFocus = (event: React.MouseEvent) => event.preventDefault();
  const atCellDisabled = readOnly || !activeCell;
  const lastRowIndex = rows.length - 1;
  const lastColumnIndex = columnCount - 1;
  const canDeleteLastRow = !readOnly && canDeleteRow(rows);
  const canDeleteLastColumn = !readOnly && canDeleteColumn(rows);
  const canDeleteSelectedRow = !readOnly && !!activeCell && canDeleteRowAt(rows, activeCell.row, headerRowIsProtected);
  const canDeleteSelectedColumn = !atCellDisabled && canDeleteColumn(rows);
  /** Hover and focus handlers that highlight what a delete button removes, only while it can. */
  const previewDeletionOf = (preview: DeletionPreview | null) => {
    const show = () => setDeletionPreview(preview);
    const hide = () => setDeletionPreview(null);
    return { onMouseEnter: show, onMouseLeave: hide, onFocus: show, onBlur: hide };
  };

  const controls = (
    <div className="table-editor-controls" role="group" aria-label="Table editing tools">
      <button
        className="btn btn--sm table-ctrl-btn"
        disabled={readOnly}
        onClick={() => updateRows((previous) => insertRowAt(previous, previous.length))}
      >
        + Row
      </button>
      <button
        className="btn btn--sm table-ctrl-btn"
        title="Delete the table's last row"
        disabled={!canDeleteLastRow}
        {...previewDeletionOf(canDeleteLastRow ? { axis: 'row', index: lastRowIndex } : null)}
        onClick={() => deleteRow(lastRowIndex)}
      >
        Delete last row
      </button>
      <div className="table-ctrl-divider" />
      <button
        className="btn btn--sm table-ctrl-btn"
        disabled={readOnly}
        onClick={() => updateRows(
          (previous) => insertColumnAt(previous, gridColumnCount(previous)),
          { kind: 'insert', columnIndex: columnCount },
        )}
      >
        + Col
      </button>
      <button
        className="btn btn--sm table-ctrl-btn"
        aria-label="Delete last column"
        title="Delete the table's last column"
        disabled={!canDeleteLastColumn}
        {...previewDeletionOf(canDeleteLastColumn ? { axis: 'column', index: lastColumnIndex } : null)}
        onClick={() => deleteColumn(lastColumnIndex)}
      >
        Delete last col
      </button>
      <div className="table-ctrl-divider" />
      <button
        className="btn btn--sm table-ctrl-btn"
        aria-label="Insert row below"
        title="Insert a row below the selected cell"
        disabled={atCellDisabled}
        onMouseDown={keepCellFocus}
        onClick={insertRowBelowActiveCell}
      >
        Insert row
      </button>
      <button
        className="btn btn--sm table-ctrl-btn"
        title="Delete the selected cell's row"
        disabled={!canDeleteSelectedRow}
        {...previewDeletionOf(canDeleteSelectedRow && activeCell ? { axis: 'row', index: activeCell.row } : null)}
        onMouseDown={keepCellFocus}
        onClick={deleteActiveRow}
      >
        Delete selected row
      </button>
      <button
        className="btn btn--sm table-ctrl-btn"
        aria-label="Insert column right"
        title="Insert a column right of the selected cell"
        disabled={atCellDisabled}
        onMouseDown={keepCellFocus}
        onClick={insertColumnRightOfActiveCell}
      >
        Insert col
      </button>
      <button
        className="btn btn--sm table-ctrl-btn"
        aria-label="Delete selected column"
        title="Delete the selected cell's column"
        disabled={!canDeleteSelectedColumn}
        {...previewDeletionOf(canDeleteSelectedColumn && activeCell ? { axis: 'column', index: activeCell.column } : null)}
        onMouseDown={keepCellFocus}
        onClick={deleteActiveColumn}
      >
        Delete selected col
      </button>
      <div className="table-ctrl-divider" />
      <button
        className="btn btn--sm table-ctrl-btn"
        aria-pressed={firstColumnPinned}
        title="Keep the first column in view while scrolling sideways"
        onMouseDown={keepCellFocus}
        onClick={toggleFirstColumnPin}
      >
        Pin first column
      </button>
    </div>
  );
  const showCellContext = !!controlsHost && cellHasFocus && !tableToolsRequested && !!activeCell;
  const toolbar = showCellContext && activeCell
    ? <TableCellContextBar rows={rows} cell={activeCell} onShowTableTools={() => setTableToolsRequested(true)} />
    : controls;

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
                    className={cellIsInDeletionPreview(deletionPreview, rowIndex, columnIndex)
                      ? 'table-grid-cell table-grid-cell--deletion-preview'
                      : 'table-grid-cell'}
                  >
                    <input
                      className="table-cell-input"
                      value={cell}
                      readOnly={readOnly}
                      data-cell={`${rowIndex}-${columnIndex}`}
                      aria-label={`Row ${rowIndex + 1}, column ${columnIndex + 1}`}
                      onFocus={(event) => handleCellFocus(event.currentTarget, { row: rowIndex, column: columnIndex })}
                      onBlur={handleCellBlur}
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
