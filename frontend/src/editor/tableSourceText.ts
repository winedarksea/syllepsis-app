// Where the source-mode text came from, so a table's grid (and so its CSV on disk) is only ever
// rebuilt from text that really is the table: its CSV as read from disk, or text the user typed or
// restored. A table's note body is always empty; parsing it would turn into an empty grid that the
// next cell edit saves over the real file.

import type { TableData } from '../types';
import { defaultTableRows } from './tableCsv';

export type SourceTextOrigin =
  /** `rowsToCsv` of the grid, whose rows came from the CSV on disk or from edits to it. */
  | 'table_csv'
  /** Typed in the source textarea, or restored from an unsaved-edit recovery. */
  | 'user_typed'
  /** A note body (empty for a table) or a placeholder; never parsed into table rows. */
  | 'note_body';

export const TABLE_SOURCE_TEXT_NOT_FROM_CSV_MESSAGE =
  'The table text on screen was not loaded from the table file, so it was not applied. '
  + 'Reopen the note to load the table again.';

export function sourceTextCanBecomeTableRows(origin: SourceTextOrigin): boolean {
  return origin !== 'note_body';
}

/** The grid for a table read from disk: an absent or empty CSV starts as the default grid. */
export function tableRowsFromDisk(data: TableData): string[][] {
  return data.rows.length > 0 ? data.rows : defaultTableRows();
}
