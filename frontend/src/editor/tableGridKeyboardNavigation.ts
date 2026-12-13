// Keyboard movement between table grid cells. Arrow keys stay inside the grid (clamped at the
// edges); Tab walks the cells in reading order but returns no target at the first and last cell,
// so the browser's own focus movement takes the user out of the table instead of trapping them.

export interface CellPosition { row: number; column: number }

/** Grid coordinates of a cell input (`data-cell="row-column"`), or null for anything else. */
export function cellPositionOf(target: EventTarget | null): CellPosition | null {
  if (!(target instanceof HTMLElement)) return null;
  const position = target.dataset.cell;
  if (!position) return null;
  const [row, column] = position.split('-').map(Number);
  return Number.isInteger(row) && Number.isInteger(column) ? { row, column } : null;
}

function tabTarget(
  isBackward: boolean, from: CellPosition, rowCount: number, columnCount: number,
): CellPosition | null {
  const { row, column } = from;
  if (isBackward) {
    if (column > 0) return { row, column: column - 1 };
    return row > 0 ? { row: row - 1, column: columnCount - 1 } : null;
  }
  if (column < columnCount - 1) return { row, column: column + 1 };
  return row < rowCount - 1 ? { row: row + 1, column: 0 } : null;
}

/** The cell keyboard navigation moves to. Null when the key isn't a navigation key, or when Tab
 *  is pressed at the grid's first/last cell and focus should leave the grid natively. */
export function navigationTarget(
  event: Pick<KeyboardEvent, 'key' | 'shiftKey'>, from: CellPosition, rowCount: number, columnCount: number,
): CellPosition | null {
  const { row, column } = from;
  switch (event.key) {
    case 'ArrowRight': return { row, column: Math.min(column + 1, columnCount - 1) };
    case 'ArrowLeft': return { row, column: Math.max(column - 1, 0) };
    case 'ArrowDown': return { row: Math.min(row + 1, rowCount - 1), column };
    case 'ArrowUp': return { row: Math.max(row - 1, 0), column };
    case 'Tab': return tabTarget(event.shiftKey, from, rowCount, columnCount);
    default: return null;
  }
}

export function clampToGrid(position: CellPosition, rowCount: number, columnCount: number): CellPosition {
  return {
    row: Math.min(position.row, rowCount - 1),
    column: Math.min(position.column, columnCount - 1),
  };
}
