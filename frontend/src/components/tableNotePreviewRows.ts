// What a peek shows of a table note: the header row and the first few rows, capped so a large
// grid costs no more to draw than a small one, plus the first row that answers a search.

import { truncateWithEllipsis } from '../lib/utils';

export const TABLE_NOTE_PREVIEW_CONFIG = {
  maximumRows: 5,
  maximumColumns: 8,
  maximumCellChars: 80,
} as const;

export interface TablePreviewRow {
  /** The row's place in the table, counting the header as row 1 (as a spreadsheet does). */
  rowNumber: number;
  cells: string[];
  /** Holds every word of the search. */
  matchesQuery: boolean;
}

export interface TableNotePreviewRows {
  header: string[];
  rows: TablePreviewRow[];
  /** A matching row from further down, shown when none of `rows` matches. */
  laterMatchingRow: TablePreviewRow | null;
  /** Sizes of the whole table (blank trailing rows and columns left out), for "5 of 24 rows". */
  totalRowCount: number;
  totalColumnCount: number;
}

function wordsOf(text: string): string[] {
  return text.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean);
}

function filledLength(row: readonly string[]): number {
  let length = row.length;
  while (length > 0 && !row[length - 1].trim()) length -= 1;
  return length;
}

/** Null when no cell holds any text. */
export function tableNotePreviewRows(table: readonly string[][], matchQuery: string): TableNotePreviewRows | null {
  let filledRowCount = 0;
  let totalColumnCount = 0;
  table.forEach((row, index) => {
    const length = filledLength(row);
    if (length > 0) filledRowCount = index + 1;
    if (length > totalColumnCount) totalColumnCount = length;
  });
  if (filledRowCount === 0) return null;

  const { maximumRows, maximumColumns, maximumCellChars } = TABLE_NOTE_PREVIEW_CONFIG;
  const shownColumnCount = Math.min(totalColumnCount, maximumColumns);
  const shownCells = (row: readonly string[]) => Array.from(
    { length: shownColumnCount }, (_, column) => truncateWithEllipsis((row[column] ?? '').trim(), maximumCellChars),
  );
  const queryWords = wordsOf(matchQuery);
  const matchesQuery = (row: readonly string[]) => {
    if (queryWords.length === 0) return false;
    const rowWords = new Set(row.flatMap(wordsOf));
    return queryWords.every((word) => rowWords.has(word));
  };
  const previewRow = (row: readonly string[], dataIndex: number): TablePreviewRow => ({
    rowNumber: dataIndex + 2, cells: shownCells(row), matchesQuery: matchesQuery(row),
  });

  const dataRows = table.slice(1, filledRowCount);
  const rows = dataRows.slice(0, maximumRows).map(previewRow);
  const laterMatchIndex = rows.some((row) => row.matchesQuery)
    ? -1
    : dataRows.findIndex((row, index) => index >= maximumRows && matchesQuery(row));
  return {
    header: shownCells(table[0]),
    rows,
    laterMatchingRow: laterMatchIndex === -1 ? null : previewRow(dataRows[laterMatchIndex], laterMatchIndex),
    totalRowCount: dataRows.length,
    totalColumnCount,
  };
}
