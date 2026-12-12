// Undo toasts for row and column deletions in the table grid. The undo puts the deleted cells
// back as a new row or column instead of resetting the table to its pre-delete rows, so edits
// made between the delete and the undo are kept. The toasts belong to this grid: they are
// dismissed when it unmounts (note switch, Source view, cells reloaded from disk), so an undo can
// never write into a different note or a table the user no longer sees.
//
// An undo puts the cells back at the index they were deleted from, which is only right while the
// grid still has the shape the delete left. So only the latest delete's toast stays live, and it
// is withdrawn as soon as the grid's row or column count moves away from that shape (an insert, a
// paste that grows the grid, Lexical's own undo of a pipe table).

import { useCallback, useEffect, useRef } from 'react';
import { useToastStore } from '../lib/toastStore';
import { gridColumnCount, restoreColumnAt, restoredColumnIndex, restoreRowAt } from './tableGridOperations';
import type { TableColumnChange } from './tableGridOperations';

type RowsTransform = (previousRows: string[][]) => string[][];
export type UpdateTableRows = (transform: RowsTransform, columnChange?: TableColumnChange) => void;

/** Row and column numbers in toasts count from 1, as the cell labels do. */
const FIRST_DISPLAYED_POSITION = 1;

interface GridShape { rowCount: number; columnCount: number }

/** A live undo toast and the grid shape its stored index is valid for. */
interface OfferedUndo { toastId: number; shapeAfterDelete: GridShape }

function sameShape(first: GridShape, second: GridShape): boolean {
  return first.rowCount === second.rowCount && first.columnCount === second.columnCount;
}

export interface TableGridDeletionUndo {
  offerUndoForDeletedRow: (rowIndex: number, deletedCells: string[]) => void;
  offerUndoForDeletedColumn: (columnIndex: number, deletedCells: string[]) => void;
}

export function useTableGridDeletionUndo(
  rows: string[][],
  updateRows: UpdateTableRows,
  readOnly: boolean,
): TableGridDeletionUndo {
  const latestRef = useRef({ rows, updateRows, readOnly });
  useEffect(() => {
    latestRef.current = { rows, updateRows, readOnly };
  });
  const offeredUndoRef = useRef<OfferedUndo | null>(null);

  const withdrawOfferedUndo = useCallback(() => {
    const offered = offeredUndoRef.current;
    if (!offered) return;
    offeredUndoRef.current = null;
    useToastStore.getState().dismissToast(offered.toastId);
  }, []);

  useEffect(() => withdrawOfferedUndo, [withdrawOfferedUndo]);

  // Runs after every render: cheap, and catches shape changes from any source.
  const currentShape: GridShape = { rowCount: rows.length, columnCount: gridColumnCount(rows) };
  useEffect(() => {
    const offered = offeredUndoRef.current;
    if (offered && !sameShape(offered.shapeAfterDelete, currentShape)) withdrawOfferedUndo();
  });

  const offerUndo = useCallback((
    message: string,
    accessibleLabel: string,
    shapeAfterDelete: GridShape,
    restore: () => void,
  ) => {
    withdrawOfferedUndo();
    const toastId = useToastStore.getState().showToast({
      kind: 'info',
      message,
      action: {
        label: 'Undo',
        accessibleLabel,
        onAction: () => {
          if (offeredUndoRef.current?.toastId !== toastId) return;
          offeredUndoRef.current = null;
          // The table may have become read-only (a failed reload) since the delete.
          if (latestRef.current.readOnly) return;
          restore();
        },
      },
    });
    offeredUndoRef.current = { toastId, shapeAfterDelete };
  }, [withdrawOfferedUndo]);

  const offerUndoForDeletedRow = useCallback((rowIndex: number, deletedCells: string[]) => {
    const rowNumber = rowIndex + FIRST_DISPLAYED_POSITION;
    const { rows: rowsBeforeDelete } = latestRef.current;
    const shapeAfterDelete = { rowCount: rowsBeforeDelete.length - 1, columnCount: gridColumnCount(rowsBeforeDelete) };
    offerUndo(`Deleted row ${rowNumber}`, `Undo: restore deleted row ${rowNumber}`, shapeAfterDelete, () => {
      latestRef.current.updateRows((previous) => restoreRowAt(previous, rowIndex, deletedCells));
    });
  }, [offerUndo]);

  const offerUndoForDeletedColumn = useCallback((columnIndex: number, deletedCells: string[]) => {
    const columnNumber = columnIndex + FIRST_DISPLAYED_POSITION;
    const { rows: rowsBeforeDelete } = latestRef.current;
    const shapeAfterDelete = { rowCount: rowsBeforeDelete.length, columnCount: gridColumnCount(rowsBeforeDelete) - 1 };
    offerUndo(`Deleted column ${columnNumber}`, `Undo: restore deleted column ${columnNumber}`, shapeAfterDelete, () => {
      // The column change names the index the cells land at, so a pipe table puts the deleted
      // column's alignment back there too.
      const { rows: currentRows, updateRows: applyUpdate } = latestRef.current;
      const insertIndex = restoredColumnIndex(currentRows, columnIndex);
      applyUpdate(
        (previous) => restoreColumnAt(previous, insertIndex, deletedCells),
        { kind: 'restore_deleted', columnIndex: insertIndex },
      );
    });
  }, [offerUndo]);

  return { offerUndoForDeletedRow, offerUndoForDeletedColumn };
}
