// What a Table note's save needs to know about its cells: whether they were edited since the last
// save (a title- or summary-only save must not rewrite the CSV) and the CSV revision the grid was
// loaded or last saved at (sent with the save so a file changed since is refused, not overwritten).

import { useCallback, useRef, useState } from 'react';
import type { StaleTableDataError } from '../lib/tableDataSaveErrors';

/** Taken synchronously with the rest of a save's snapshot. */
export interface TableCellsSaveSnapshot {
  cellsEditedSinceLastSave: boolean;
  cellsEditRevision: number;
  expectedCsvRevision: string | null;
}

export function useTableCellsSaveState() {
  const csvRevisionRef = useRef<string | null>(null);
  // Edit counters, not a boolean: a cell edit typed while a save runs must stay unsaved after it.
  const cellsEditRevisionRef = useRef(0);
  const cellsSavedEditRevisionRef = useRef(0);
  const staleTableConflictRef = useRef<StaleTableDataError | null>(null);
  const [staleTableConflict, setStaleTableConflictState] = useState<StaleTableDataError | null>(null);

  const setStaleTableConflict = useCallback((conflict: StaleTableDataError | null) => {
    staleTableConflictRef.current = conflict;
    setStaleTableConflictState(conflict);
  }, []);

  /** The grid now shows the file at `csvRevision` (null when the cells could not be read). */
  const recordCellsLoaded = useCallback((csvRevision: string | null) => {
    csvRevisionRef.current = csvRevision;
    cellsSavedEditRevisionRef.current = cellsEditRevisionRef.current;
    setStaleTableConflict(null);
  }, [setStaleTableConflict]);

  const markCellsEdited = useCallback(() => {
    cellsEditRevisionRef.current += 1;
  }, []);

  const snapshotCellsForSave = useCallback((): TableCellsSaveSnapshot => ({
    cellsEditedSinceLastSave: cellsEditRevisionRef.current !== cellsSavedEditRevisionRef.current,
    cellsEditRevision: cellsEditRevisionRef.current,
    expectedCsvRevision: csvRevisionRef.current,
  }), []);

  const recordCellsSaved = useCallback((snapshot: TableCellsSaveSnapshot, csvRevision: string) => {
    csvRevisionRef.current = csvRevision;
    cellsSavedEditRevisionRef.current = snapshot.cellsEditRevision;
    setStaleTableConflict(null);
  }, [setStaleTableConflict]);

  /** The user chose to overwrite the changed file: the next save expects its current revision. */
  const acceptChangedFileForOverwrite = useCallback(() => {
    const conflict = staleTableConflictRef.current;
    if (!conflict) return;
    csvRevisionRef.current = conflict.currentCsvRevision;
    setStaleTableConflict(null);
  }, [setStaleTableConflict]);

  return {
    staleTableConflict,
    setStaleTableConflict,
    recordCellsLoaded,
    markCellsEdited,
    snapshotCellsForSave,
    recordCellsSaved,
    acceptChangedFileForOverwrite,
  };
}
