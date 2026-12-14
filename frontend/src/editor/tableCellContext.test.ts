import { describe, expect, it } from 'vitest';
import { tableCellContext, tableCellContextText } from './tableCellContext';

const TRIALS = [['Trial', 'Range', 'Notes'], ['Trial 10', '12 m', ''], ['', '', '']];

describe('tableCellContext', () => {
  it('names a body cell by its row label and column header', () => {
    expect(tableCellContextText(TRIALS, { row: 1, column: 1 })).toBe('Trial 10 · Range');
  });

  it('falls back to 1-based positions for a blank row label or header', () => {
    const blankHeader = [['Trial', ''], ['', 'x']];
    expect(tableCellContext(blankHeader, { row: 1, column: 1 })).toEqual({ rowLabel: 'Row 2', columnLabel: 'Column 2' });
  });

  it('calls the header row the header row', () => {
    expect(tableCellContext(TRIALS, { row: 0, column: 2 })).toEqual({ rowLabel: 'Header row', columnLabel: 'Notes' });
  });
});
