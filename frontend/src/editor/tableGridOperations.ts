// Row and column edits for the table grid (table notes and pipe tables in notes). Pure functions
// on a rectangular grid; each returns a new grid and never removes the last row or column, so a
// table can't be emptied into something the grid has nothing left to show.

/** Column structure changes, reported alongside a rows transform so a caller that keeps
 *  per-column data (a pipe table's alignments) can apply the same change. */
export type TableColumnChange =
  | { kind: 'insert'; columnIndex: number }
  | { kind: 'delete'; columnIndex: number }
  /** An undo putting back the most recently deleted column; a caller restores its own data for it. */
  | { kind: 'restore_deleted'; columnIndex: number };

/** The grid's first row: a pipe table's header line, styled as a header in table notes too. */
export const HEADER_ROW_INDEX = 0;
const DEFAULT_COLUMN_COUNT_FOR_EMPTY_GRID = 3;
const MINIMUM_ROW_COUNT = 1;
const MINIMUM_COLUMN_COUNT = 1;

export function gridColumnCount(rows: string[][]): number {
  return rows[0]?.length ?? 0;
}

export function canDeleteRow(rows: string[][]): boolean {
  return rows.length > MINIMUM_ROW_COUNT;
}

export function canDeleteColumn(rows: string[][]): boolean {
  return gridColumnCount(rows) > MINIMUM_COLUMN_COUNT;
}

export function insertRowAt(rows: string[][], rowIndex: number): string[][] {
  const columnCount = gridColumnCount(rows) || DEFAULT_COLUMN_COUNT_FOR_EMPTY_GRID;
  const emptyRow = Array<string>(columnCount).fill('');
  return [...rows.slice(0, rowIndex), emptyRow, ...rows.slice(rowIndex)];
}

/** `headerRowIsProtected`: a pipe table's header can't be deleted, or the first data row would
 *  be written out as the header line. */
export function canDeleteRowAt(rows: string[][], rowIndex: number, headerRowIsProtected: boolean): boolean {
  if (!canDeleteRow(rows) || rowIndex < 0 || rowIndex >= rows.length) return false;
  return !(headerRowIsProtected && rowIndex === HEADER_ROW_INDEX);
}

export function deleteRowAt(rows: string[][], rowIndex: number, headerRowIsProtected = false): string[][] {
  if (!canDeleteRowAt(rows, rowIndex, headerRowIsProtected)) return rows;
  return rows.filter((_, index) => index !== rowIndex);
}

export function insertColumnAt(rows: string[][], columnIndex: number): string[][] {
  return rows.map((row) => [...row.slice(0, columnIndex), '', ...row.slice(columnIndex)]);
}

export function deleteColumnAt(rows: string[][], columnIndex: number): string[][] {
  if (!canDeleteColumn(rows)) return rows;
  return rows.map((row) => row.filter((_, index) => index !== columnIndex));
}

/** Applies a column change to per-column values, filling an inserted or restored column with `fill`. */
export function applyColumnChange<T>(values: T[], change: TableColumnChange, fill: T): T[] {
  if (change.kind !== 'delete') {
    return [...values.slice(0, change.columnIndex), fill, ...values.slice(change.columnIndex)];
  }
  return values.filter((_, index) => index !== change.columnIndex);
}

/** The cells of one column, top to bottom: what an undo needs to put a deleted column back. */
export function columnCellsAt(rows: string[][], columnIndex: number): string[] {
  return rows.map((row) => row[columnIndex] ?? '');
}

function padRowToWidth(row: string[], width: number): string[] {
  return row.length >= width ? row : [...row, ...Array<string>(width - row.length).fill('')];
}

/** Puts a deleted row back at `rowIndex` (or at the end, if the grid has since shrunk). Never
 *  drops a cell: when the grid has since lost columns, every row is widened to fit the restored
 *  one, so the undo can only add data. */
export function restoreRowAt(rows: string[][], rowIndex: number, cells: string[]): string[][] {
  const width = Math.max(gridColumnCount(rows), cells.length);
  const widenedRows = rows.map((row) => padRowToWidth(row, width));
  const insertIndex = Math.min(Math.max(rowIndex, 0), widenedRows.length);
  return [...widenedRows.slice(0, insertIndex), padRowToWidth(cells, width), ...widenedRows.slice(insertIndex)];
}

/** Where `restoreColumnAt` inserts: the original index, or the end if the grid has since narrowed. */
export function restoredColumnIndex(rows: string[][], columnIndex: number): number {
  return Math.min(Math.max(columnIndex, 0), gridColumnCount(rows));
}

/** Puts a deleted column back. Rows deleted since are re-added (empty apart from the restored
 *  cell) rather than dropping the cells that belonged to them. */
export function restoreColumnAt(rows: string[][], columnIndex: number, cells: string[]): string[][] {
  const columnCount = gridColumnCount(rows);
  const extraRows = Math.max(cells.length - rows.length, 0);
  const tallEnoughRows = [...rows, ...Array.from({ length: extraRows }, () => Array<string>(columnCount).fill(''))];
  const insertIndex = restoredColumnIndex(rows, columnIndex);
  return tallEnoughRows.map((row, rowIndex) => [
    ...row.slice(0, insertIndex), cells[rowIndex] ?? '', ...row.slice(insertIndex),
  ]);
}
