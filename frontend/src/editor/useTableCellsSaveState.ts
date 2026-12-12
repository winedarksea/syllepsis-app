// What a Table note's save needs to know about its cells: the grid rows, whether they were edited
// since the last save (a title- or summary-only save must not rewrite the CSV) and the CSV revision
// the grid was loaded or last saved at (sent with the save so a file changed since is refused, not
// overwritten).
//
// The rows live here, beside the edit counter, so both are updated in the same synchronous step: a
// save started in the same task as an edit (before React re-renders) must see the edited rows and
// the bumped counter together, or it would write the pre-edit grid and mark the edit saved.

import { useCallback, useRef, useState } from 'react';
import type { StaleTableDataError } from '../lib/tableDataSaveErrors';

/** Taken synchronously with the rest of a save's snapshot. */
export interface TableCellsSaveSnapshot {
  gridRows: string[][];
  cellsEditedSinceLastSave: boolean;
  cellsEditRevision: number;
  expectedCsvRevision: string | null;
}

export function useTableCellsSaveState() {
  const [rows, setRowsState] = useState<string[][]>([]);
  const latestRowsRef = useRef<string[][]>([]);
  const csvRevisionRef = useRef<string | null>(null);
  // Edit counters, not a boolean: a cell edit typed while a save runs must stay unsaved after it.
  const cellsEditRevisionRef = useRef(0);
  const cellsSavedEditRevisionRef = useRef(0);
  const staleTableConflictRef = useRef<StaleTableDataError | null>(null);
  const [staleTableConflict, setStaleTableConflictState] = useState<StaleTableDataError | null>(null);

  // Counts every time the rows are replaced from outside the grid (loaded or reloaded from disk,
  // CSV typed in source mode). The grid is keyed by it, so its undo toasts, which hold cells and
  // indices from the replaced rows, are withdrawn instead of writing a discarded draft back.
  const [cellsReplacedGeneration, setCellsReplacedGeneration] = useState(0);

  const setStaleTableConflict = useCallback((conflict: StaleTableDataError | null) => {
    staleTableConflictRef.current = conflict;
    setStaleTableConflictState(conflict);
  }, []);

  const setRows = useCallback((nextRows: string[][]) => {
    latestRowsRef.current = nextRows;
    setRowsState(nextRows);
  }, []);

  /** Replaces the rows from outside the grid without counting an edit (CSV typed in source mode
   *  was counted as typed). */
  const showRows = useCallback((nextRows: string[][]) => {
    setRows(nextRows);
    setCellsReplacedGeneration((generation) => generation + 1);
  }, [setRows]);

  const readLatestRows = useCallback(() => latestRowsRef.current, []);

  const markCellsEdited = useCallback(() => {
    cellsEditRevisionRef.current += 1;
  }, []);

  /** A grid edit: applied to the latest rows (not React's pending state) and counted at once. */
  const editRows = useCallback((transform: (previousRows: string[][]) => string[][]) => {
    setRows(transform(latestRowsRef.current));
    markCellsEdited();
  }, [markCellsEdited, setRows]);

  /** The grid now shows the file at `csvRevision` (null when the cells could not be read). */
  const recordCellsLoaded = useCallback((loadedRows: string[][], csvRevision: string | null) => {
    showRows(loadedRows);
    csvRevisionRef.current = csvRevision;
    cellsSavedEditRevisionRef.current = cellsEditRevisionRef.current;
    setStaleTableConflict(null);
  }, [setStaleTableConflict, showRows]);

  const snapshotCellsForSave = useCallback((): TableCellsSaveSnapshot => ({
    gridRows: latestRowsRef.current,
    cellsEditedSinceLastSave: cellsEditRevisionRef.current !== cellsSavedEditRevisionRef.current,
    cellsEditRevision: cellsEditRevisionRef.current,
    expectedCsvRevision: csvRevisionRef.current,
  }), []);

  /** Only edits up to `snapshot` count as saved; later ones stay unsaved. */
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
    rows,
    cellsReplacedGeneration,
    readLatestRows,
    showRows,
    editRows,
    staleTableConflict,
    setStaleTableConflict,
    recordCellsLoaded,
    markCellsEdited,
    snapshotCellsForSave,
    recordCellsSaved,
    acceptChangedFileForOverwrite,
  };
}
