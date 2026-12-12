// Row and column edits for the table grid (table notes and pipe tables in notes). Pure functions
// on a rectangular grid; each returns a new grid and never removes the last row or column, so a
// table can't be emptied into something the grid has nothing left to show.

/** Column structure changes, reported alongside a rows transform so a caller that keeps
 *  per-column data (a pipe table's alignments) can apply the same change. */
export type TableColumnChange =
  | { kind: 'insert'; columnIndex: number }
  | { kind: 'delete'; columnIndex: number };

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

/** Applies a column change to per-column values, filling an inserted column with `fill`. */
export function applyColumnChange<T>(values: T[], change: TableColumnChange, fill: T): T[] {
  if (change.kind === 'insert') {
    return [...values.slice(0, change.columnIndex), fill, ...values.slice(change.columnIndex)];
  }
  return values.filter((_, index) => index !== change.columnIndex);
}
