// Compact (phone) replacement for the table tools while a cell has focus: the panned-away row label
// and column header as one line, plus "Table tools" to bring the structural controls back.

import type { CellPosition } from './tableGridKeyboardNavigation';
import { tableCellContextText } from './tableCellContext';

interface TableCellContextBarProps {
  rows: string[][];
  cell: CellPosition;
  onShowTableTools: () => void;
}

export function TableCellContextBar({ rows, cell, onShowTableTools }: TableCellContextBarProps) {
  return (
    <div className="table-cell-context-bar" role="group" aria-label="Selected cell">
      <p className="table-cell-context-line" data-testid="table-cell-context-line">
        {tableCellContextText(rows, cell)}
      </p>
      <button
        type="button"
        className="btn btn--sm table-ctrl-btn"
        // Keeps focus (and a phone's keyboard) on the cell.
        onMouseDown={(event) => event.preventDefault()}
        onClick={onShowTableTools}
      >
        Table tools
      </button>
    </div>
  );
}
