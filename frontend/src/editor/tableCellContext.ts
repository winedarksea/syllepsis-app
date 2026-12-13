// What a focused table cell is about, in words: its row's label (the first column's value) and its
// column's header (the header row's value). On a phone the grid pans away from both, so the compact
// toolbar shows them as "Trial 10 · Range" while a cell has focus.

import { HEADER_ROW_INDEX } from './tableGridOperations';
import type { CellPosition } from './tableGridKeyboardNavigation';

/** The column whose values name the rows, and the one "Pin first column" keeps in view. */
export const ROW_LABEL_COLUMN_INDEX = 0;
export const TABLE_CELL_CONTEXT_SEPARATOR = ' · ';

export interface TableCellContext { rowLabel: string; columnLabel: string }

/** Row label and column header for a cell, falling back to its 1-based position when blank. */
export function tableCellContext(rows: string[][], cell: CellPosition): TableCellContext {
  const rowLabel = cell.row === HEADER_ROW_INDEX
    ? 'Header row'
    : rows[cell.row]?.[ROW_LABEL_COLUMN_INDEX]?.trim() || `Row ${cell.row + 1}`;
  const columnLabel = rows[HEADER_ROW_INDEX]?.[cell.column]?.trim() || `Column ${cell.column + 1}`;
  return { rowLabel, columnLabel };
}

export function tableCellContextText(rows: string[][], cell: CellPosition): string {
  const { rowLabel, columnLabel } = tableCellContext(rows, cell);
  return `${rowLabel}${TABLE_CELL_CONTEXT_SEPARATOR}${columnLabel}`;
}
