// The rows and the edit counter must move together synchronously: a save started in the same task
// as an edit (before React re-renders) reads both, and only the edits it sent may count as saved.
import { act, renderHook } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { useTableCellsSaveState } from './useTableCellsSaveState';

function renderLoadedTable() {
  const view = renderHook(() => useTableCellsSaveState());
  act(() => view.result.current.recordCellsLoaded([['a1', 'a2']], 'revision-loaded'));
  return view;
}

describe('useTableCellsSaveState', () => {
  it('a snapshot taken in the same task as an edit sees the edited rows, before any re-render', () => {
    const { result } = renderLoadedTable();
    const cells = result.current;
    let snapshot = cells.snapshotCellsForSave();
    act(() => {
      cells.editRows((previousRows) => [['first', previousRows[0][1]]]);
      snapshot = cells.snapshotCellsForSave();
    });
    expect(snapshot.gridRows).toEqual([['first', 'a2']]);
    expect(snapshot.cellsEditedSinceLastSave).toBe(true);
  });

  it('an edit after the snapshot stays unsaved once that save is recorded', () => {
    const { result } = renderLoadedTable();
    act(() => result.current.editRows(() => [['first', 'a2']]));
    const inFlightSave = result.current.snapshotCellsForSave();
    act(() => result.current.editRows((previousRows) => [['second', previousRows[0][1]]]));
    act(() => result.current.recordCellsSaved(inFlightSave, 'revision-after-first-save'));

    const nextSave = result.current.snapshotCellsForSave();
    expect(nextSave.cellsEditedSinceLastSave).toBe(true);
    expect(nextSave.gridRows).toEqual([['second', 'a2']]);
    expect(nextSave.expectedCsvRevision).toBe('revision-after-first-save');
  });
});
