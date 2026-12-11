// Spreadsheet grid for table notes: cell editing, row/column controls, arrow/Tab navigation, and
// paste. A multi-cell paste fills in from the focused cell instead of replacing the table, so
// pasting a snippet into one cell can never wipe the rest of the data.

import { useCallback } from 'react';
import { createPortal } from 'react-dom';
import { parsePastedGrid, pasteGridIntoRows } from './tableCsv';

type RowsTransform = (previousRows: string[][]) => string[][];

interface TableGridEditorProps {
  controlsHost?: HTMLElement | null;
  rows: string[][];
  /** True when the table could not be loaded: editing would overwrite data never shown. */
  readOnly: boolean;
  /** Applies an edit and marks the note dirty. */
  updateRows: (transform: RowsTransform) => void;
  onPasteError: (message: string) => void;
}

function focusedCellPosition(target: EventTarget | null): { row: number; column: number } | null {
  if (!(target instanceof HTMLElement)) return null;
  const position = target.dataset.cell;
  if (!position) return null;
  const [row, column] = position.split('-').map(Number);
  return Number.isInteger(row) && Number.isInteger(column) ? { row, column } : null;
}

export function TableGridEditor({ controlsHost, rows, readOnly, updateRows, onPasteError }: TableGridEditorProps) {
  const columnCount = rows[0]?.length ?? 0;

  const updateCell = useCallback((rowIndex: number, columnIndex: number, value: string) => {
    updateRows((previous) => {
      const next = previous.map((row) => [...row]);
      next[rowIndex][columnIndex] = value;
      return next;
    });
  }, [updateRows]);

  const handleCellKeyDown = useCallback((
    event: React.KeyboardEvent<HTMLInputElement>, rowIndex: number, columnIndex: number,
  ) => {
    const rowCount = rows.length;
    let targetRow = rowIndex;
    let targetColumn = columnIndex;
    if (event.key === 'ArrowRight' && columnIndex < columnCount - 1) targetColumn = columnIndex + 1;
    else if (event.key === 'ArrowLeft' && columnIndex > 0) targetColumn = columnIndex - 1;
    else if (event.key === 'ArrowDown' && rowIndex < rowCount - 1) targetRow = rowIndex + 1;
    else if (event.key === 'ArrowUp' && rowIndex > 0) targetRow = rowIndex - 1;
    else if (event.key === 'Tab') {
      event.preventDefault();
      if (event.shiftKey) {
        if (columnIndex > 0) targetColumn = columnIndex - 1;
        else if (rowIndex > 0) { targetRow = rowIndex - 1; targetColumn = columnCount - 1; }
      } else if (columnIndex < columnCount - 1) {
        targetColumn = columnIndex + 1;
      } else if (rowIndex < rowCount - 1) {
        targetRow = rowIndex + 1;
        targetColumn = 0;
      }
    } else {
      return;
    }
    document.querySelector<HTMLInputElement>(`[data-cell="${targetRow}-${targetColumn}"]`)?.focus();
  }, [columnCount, rows.length]);

  const handlePaste = useCallback((event: React.ClipboardEvent) => {
    if (readOnly) return;
    const pasted = parsePastedGrid(event.clipboardData.getData('text'));
    // Single-line text goes into the focused cell through the input's own paste.
    if (pasted.kind === 'not_grid') return;
    event.preventDefault();
    if (pasted.kind === 'invalid') {
      onPasteError(pasted.error);
      return;
    }
    const focusedCell = focusedCellPosition(event.target);
    if (focusedCell) {
      updateRows((previous) => pasteGridIntoRows(previous, pasted.rows, focusedCell.row, focusedCell.column));
    } else {
      updateRows(() => pasted.rows);
    }
  }, [onPasteError, readOnly, updateRows]);

  const controls = (
    <div className="table-editor-controls" role="group" aria-label="Table editing tools">
      <button
        className="btn btn--sm table-ctrl-btn"
        disabled={readOnly}
        onClick={() => updateRows((previous) => [...previous, Array(previous[0]?.length ?? 3).fill('')])}
      >
        + Row
      </button>
      <button
        className="btn btn--sm table-ctrl-btn"
        disabled={readOnly || rows.length <= 1}
        onClick={() => updateRows((previous) => previous.length > 1 ? previous.slice(0, -1) : previous)}
      >
        − Row
      </button>
      <div className="table-ctrl-divider" />
      <button
        className="btn btn--sm table-ctrl-btn"
        disabled={readOnly}
        onClick={() => updateRows((previous) => previous.map((row) => [...row, '']))}
      >
        + Col
      </button>
      <button
        className="btn btn--sm table-ctrl-btn"
        disabled={readOnly || columnCount <= 1}
        onClick={() => updateRows((previous) => (previous[0]?.length ?? 0) > 1
          ? previous.map((row) => row.slice(0, -1))
          : previous)}
      >
        − Col
      </button>
    </div>
  );

  return (
    <div className="table-editor-area">
      {controlsHost ? createPortal(controls, controlsHost) : controls}
      <div className="table-editor-scroll" onPaste={handlePaste}>
        <table className="table-grid">
          <tbody>
            {rows.map((row, rowIndex) => (
              <tr key={rowIndex} className={rowIndex === 0 ? 'table-header-row' : ''}>
                {row.map((cell, columnIndex) => (
                  <td key={columnIndex} className="table-grid-cell">
                    <input
                      className="table-cell-input"
                      value={cell}
                      readOnly={readOnly}
                      data-cell={`${rowIndex}-${columnIndex}`}
                      onChange={(event) => updateCell(rowIndex, columnIndex, event.target.value)}
                      onKeyDown={(event) => handleCellKeyDown(event, rowIndex, columnIndex)}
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
