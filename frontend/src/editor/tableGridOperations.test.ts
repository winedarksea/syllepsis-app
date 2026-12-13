import { describe, expect, it } from 'vitest';
import { columnCellsAt, restoreColumnAt, restoredColumnIndex, restoreRowAt } from './tableGridOperations';

describe('restoreRowAt', () => {
  it('puts the row back at its index', () => {
    expect(restoreRowAt([['a'], ['c']], 1, ['b'])).toEqual([['a'], ['b'], ['c']]);
  });

  it('appends when the grid has shrunk below the index', () => {
    expect(restoreRowAt([['a']], 5, ['z'])).toEqual([['a'], ['z']]);
  });

  it('widens the grid instead of dropping cells when columns were deleted since', () => {
    expect(restoreRowAt([['a'], ['c']], 1, ['b1', 'b2'])).toEqual([['a', ''], ['b1', 'b2'], ['c', '']]);
  });

  it('pads the restored row when columns were added since', () => {
    expect(restoreRowAt([['a', 'x']], 1, ['b'])).toEqual([['a', 'x'], ['b', '']]);
  });
});

describe('restoreColumnAt', () => {
  const rows = [['a', 'c'], ['d', 'f']];

  it('puts the column back at its index', () => {
    expect(restoreColumnAt(rows, 1, ['b', 'e'])).toEqual([['a', 'b', 'c'], ['d', 'e', 'f']]);
    expect(columnCellsAt([['a', 'b', 'c'], ['d', 'e', 'f']], 1)).toEqual(['b', 'e']);
  });

  it('appends when the grid has narrowed below the index', () => {
    expect(restoredColumnIndex(rows, 9)).toBe(2);
    expect(restoreColumnAt(rows, 9, ['x', 'y'])).toEqual([['a', 'c', 'x'], ['d', 'f', 'y']]);
  });

  it('re-adds rows deleted since rather than dropping their cells', () => {
    expect(restoreColumnAt([['a', 'c']], 1, ['b', 'e'])).toEqual([['a', 'b', 'c'], ['', 'e', '']]);
  });

  it('fills rows added since with an empty cell', () => {
    expect(restoreColumnAt(rows, 0, ['z'])).toEqual([['z', 'a', 'c'], ['', 'd', 'f']]);
  });
});
