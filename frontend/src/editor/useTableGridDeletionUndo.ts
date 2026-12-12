// Undo toasts for row and column deletions in the table grid. The undo puts the deleted cells
// back as a new row or column instead of resetting the table to its pre-delete rows, so edits
// made between the delete and the undo are kept. The toasts belong to this grid: they are
// dismissed when it unmounts (note switch, Source view), so an undo can never write into a
// different note or a table the user no longer sees.

import { useCallback, useEffect, useRef } from 'react';
import { useToastStore } from '../lib/toastStore';
import { restoreColumnAt, restoredColumnIndex, restoreRowAt } from './tableGridOperations';
import type { TableColumnChange } from './tableGridOperations';

type RowsTransform = (previousRows: string[][]) => string[][];
export type UpdateTableRows = (transform: RowsTransform, columnChange?: TableColumnChange) => void;

/** Row and column numbers in toasts count from 1, as the cell labels do. */
const FIRST_DISPLAYED_POSITION = 1;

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
  const offeredToastIdsRef = useRef(new Set<number>());

  useEffect(() => {
    const offeredToastIds = offeredToastIdsRef.current;
    return () => {
      const { dismissToast } = useToastStore.getState();
      for (const toastId of offeredToastIds) dismissToast(toastId);
      offeredToastIds.clear();
    };
  }, []);

  const offerUndo = useCallback((message: string, accessibleLabel: string, restore: () => void) => {
    const toastId = useToastStore.getState().showToast({
      kind: 'info',
      message,
      action: {
        label: 'Undo',
        accessibleLabel,
        onAction: () => {
          offeredToastIdsRef.current.delete(toastId);
          // The table may have become read-only (a failed reload) since the delete.
          if (latestRef.current.readOnly) return;
          restore();
        },
      },
    });
    offeredToastIdsRef.current.add(toastId);
  }, []);

  const offerUndoForDeletedRow = useCallback((rowIndex: number, deletedCells: string[]) => {
    const rowNumber = rowIndex + FIRST_DISPLAYED_POSITION;
    offerUndo(`Deleted row ${rowNumber}`, `Undo: restore deleted row ${rowNumber}`, () => {
      latestRef.current.updateRows((previous) => restoreRowAt(previous, rowIndex, deletedCells));
    });
  }, [offerUndo]);

  const offerUndoForDeletedColumn = useCallback((columnIndex: number, deletedCells: string[]) => {
    const columnNumber = columnIndex + FIRST_DISPLAYED_POSITION;
    offerUndo(`Deleted column ${columnNumber}`, `Undo: restore deleted column ${columnNumber}`, () => {
      // The column change names the index the cells land at, so a pipe table puts its
      // alignment slot there too.
      const { rows: currentRows, updateRows: applyUpdate } = latestRef.current;
      const insertIndex = restoredColumnIndex(currentRows, columnIndex);
      applyUpdate(
        (previous) => restoreColumnAt(previous, insertIndex, deletedCells),
        { kind: 'insert', columnIndex: insertIndex },
      );
    });
  }, [offerUndo]);

  return { offerUndoForDeletedRow, offerUndoForDeletedColumn };
}
