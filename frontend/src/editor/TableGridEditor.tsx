// Spreadsheet grid for table notes and for pipe tables inside a note: cell editing, row/column
// controls, arrow/Tab navigation, and paste. A multi-cell paste fills in from the focused cell
// instead of replacing the table, so pasting a snippet into one cell can never wipe the rest of
// the data. Every cell lookup is scoped to this grid's own container: a note can hold several
// grids, and they all use the same `data-cell` coordinates.

import { useCallback, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { parsePastedGrid, pasteGridIntoRows } from './tableCsv';
import {
  canDeleteColumn,
  canDeleteRow,
  canDeleteRowAt,
  deleteColumnAt,
  deleteRowAt,
  gridColumnCount,
  HEADER_ROW_INDEX,
  insertColumnAt,
  insertRowAt,
} from './tableGridOperations';
import type { TableColumnChange } from './tableGridOperations';

type RowsTransform = (previousRows: string[][]) => string[][];

interface CellPosition { row: number; column: number }

interface TableGridEditorProps {
  controlsHost?: HTMLElement | null;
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

function cellPositionOf(target: EventTarget | null): CellPosition | null {
  if (!(target instanceof HTMLElement)) return null;
  const position = target.dataset.cell;
  if (!position) return null;
  const [row, column] = position.split('-').map(Number);
  return Number.isInteger(row) && Number.isInteger(column) ? { row, column } : null;
}

/** The cell keyboard navigation moves to, or null when the key isn't a navigation key. */
function navigationTarget(
  event: KeyboardEvent, from: CellPosition, rowCount: number, columnCount: number,
): CellPosition | null {
  const { row, column } = from;
  switch (event.key) {
    case 'ArrowRight': return { row, column: Math.min(column + 1, columnCount - 1) };
    case 'ArrowLeft': return { row, column: Math.max(column - 1, 0) };
    case 'ArrowDown': return { row: Math.min(row + 1, rowCount - 1), column };
    case 'ArrowUp': return { row: Math.max(row - 1, 0), column };
    case 'Tab':
      if (event.shiftKey) {
        if (column > 0) return { row, column: column - 1 };
        return row > 0 ? { row: row - 1, column: columnCount - 1 } : from;
      }
      if (column < columnCount - 1) return { row, column: column + 1 };
      return row < rowCount - 1 ? { row: row + 1, column: 0 } : from;
    default: return null;
  }
}

function clampToGrid(position: CellPosition, rowCount: number, columnCount: number): CellPosition {
  return {
    row: Math.min(position.row, rowCount - 1),
    column: Math.min(position.column, columnCount - 1),
  };
}

export function TableGridEditor({
  controlsHost, rows, readOnly, updateRows, onPasteError, variant = 'note',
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

  const insertRowBelowActiveCell = () => {
    if (!activeCell) return;
    updateRows((previous) => insertRowAt(previous, activeCell.row + 1));
    setCellToFocusAfterRender({ row: activeCell.row + 1, column: activeCell.column });
  };
  const deleteActiveRow = () => {
    if (!activeCell) return;
    updateRows((previous) => deleteRowAt(previous, activeCell.row, headerRowIsProtected));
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
    updateRows(
      (previous) => deleteColumnAt(previous, activeCell.column),
      { kind: 'delete', columnIndex: activeCell.column },
    );
    setCellToFocusAfterRender(activeCell);
  };
  // Keeps focus (and a phone's keyboard) on the cell while an at-cell button is pressed.
  const keepCellFocus = (event: React.MouseEvent) => event.preventDefault();
  const atCellDisabled = readOnly || !activeCell;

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
        disabled={readOnly || !canDeleteRow(rows)}
        onClick={() => updateRows((previous) => deleteRowAt(previous, previous.length - 1, headerRowIsProtected))}
      >
        − Row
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
        disabled={readOnly || !canDeleteColumn(rows)}
        onClick={() => updateRows(
          (previous) => deleteColumnAt(previous, gridColumnCount(previous) - 1),
          { kind: 'delete', columnIndex: columnCount - 1 },
        )}
      >
        − Col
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
        aria-label="Delete row"
        title="Delete the selected cell's row"
        disabled={readOnly || !activeCell || !canDeleteRowAt(rows, activeCell.row, headerRowIsProtected)}
        onMouseDown={keepCellFocus}
        onClick={deleteActiveRow}
      >
        Delete row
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
        aria-label="Delete column"
        title="Delete the selected cell's column"
        disabled={atCellDisabled || !canDeleteColumn(rows)}
        onMouseDown={keepCellFocus}
        onClick={deleteActiveColumn}
      >
        Delete col
      </button>
    </div>
  );

  return (
    <div className={`table-editor-area table-editor-area--${variant}`}>
      {controlsHost ? createPortal(controls, controlsHost) : controls}
      <div className="table-editor-scroll" ref={gridContainerRef}>
        <table className="table-grid">
          <tbody>
            {rows.map((row, rowIndex) => (
              <tr key={rowIndex} className={rowIndex === HEADER_ROW_INDEX ? 'table-header-row' : ''}>
                {row.map((cell, columnIndex) => (
                  <td key={columnIndex} className="table-grid-cell">
                    <input
                      className="table-cell-input"
                      value={cell}
                      readOnly={readOnly}
                      data-cell={`${rowIndex}-${columnIndex}`}
                      aria-label={`Row ${rowIndex + 1}, column ${columnIndex + 1}`}
                      onFocus={() => setFocusedCell({ row: rowIndex, column: columnIndex })}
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
