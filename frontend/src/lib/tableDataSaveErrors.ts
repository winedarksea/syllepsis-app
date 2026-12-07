// Turns a `save_table_data` rejection (Rust `TableDataCommandError`) into a `StaleTableDataError`
// carrying the file's current revision, or a plain message string for every other failure, so
// `String(error)` reporting keeps working.

import type { TableDataCommandError } from '../types';

/** The table's CSV changed on disk since the grid was loaded or last saved; nothing was written.
 * Overwriting means re-saving with `currentCsvRevision`, only after the user chose to. */
export class StaleTableDataError extends Error {
  readonly currentCsvRevision: string;

  constructor(message: string, currentCsvRevision: string) {
    super(message);
    this.name = 'StaleTableDataError';
    this.currentCsvRevision = currentCsvRevision;
  }
}

const TABLE_DATA_COMMAND_ERROR_KINDS = new Set(['stale_table_data', 'failed']);

function isTableDataCommandError(error: unknown): error is TableDataCommandError {
  if (typeof error !== 'object' || error === null) return false;
  const kind = (error as { kind?: unknown }).kind;
  return typeof kind === 'string' && TABLE_DATA_COMMAND_ERROR_KINDS.has(kind);
}

export function toTableDataSaveError(error: unknown): unknown {
  if (!isTableDataCommandError(error)) return error;
  if (error.kind === 'stale_table_data') {
    return new StaleTableDataError(error.message, error.current_csv_revision);
  }
  return error.message;
}
