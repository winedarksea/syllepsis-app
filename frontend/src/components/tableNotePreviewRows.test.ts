import { describe, expect, it } from 'vitest';
import { TABLE_NOTE_PREVIEW_CONFIG, tableNotePreviewRows } from './tableNotePreviewRows';

const HEADER = ['Speaker', 'Azimuth'];
const speakerRows = (count: number) => Array.from({ length: count }, (_, index) => [`S${index + 1}`, `${index * 15}°`]);

describe('tableNotePreviewRows', () => {
  it('caps rows, columns and cell text, and reports the full size', () => {
    const wideRow = Array.from({ length: 20 }, (_, column) => `c${column} ${'x'.repeat(200)}`);
    const preview = tableNotePreviewRows([wideRow, ...Array.from({ length: 30 }, () => wideRow)], '')!;
    expect(preview.rows).toHaveLength(TABLE_NOTE_PREVIEW_CONFIG.maximumRows);
    expect(preview.header).toHaveLength(TABLE_NOTE_PREVIEW_CONFIG.maximumColumns);
    expect(preview.header[0].length).toBeLessThanOrEqual(TABLE_NOTE_PREVIEW_CONFIG.maximumCellChars + 1);
    expect(preview).toMatchObject({ totalRowCount: 30, totalColumnCount: 20 });
  });

  it('marks a shown row that holds every query word, as whole words', () => {
    const preview = tableNotePreviewRows([HEADER, ...speakerRows(3)], 's1 0')!;
    expect(preview.rows.map((row) => row.matchesQuery)).toEqual([true, false, false]);
    expect(preview.laterMatchingRow).toBeNull();
  });

  it('adds the first matching row from below the shown ones', () => {
    const preview = tableNotePreviewRows([HEADER, ...speakerRows(12)], 's12')!;
    expect(preview.laterMatchingRow).toMatchObject({ rowNumber: 13, cells: ['S12', '165°'], matchesQuery: true });
  });

  it('is null for a blank grid and ignores blank trailing rows and columns', () => {
    expect(tableNotePreviewRows([['', ''], [' ', '']], 'x')).toBeNull();
    expect(tableNotePreviewRows([['A', ''], ['1', ''], ['', '']], '')).toMatchObject({ totalRowCount: 1, totalColumnCount: 1 });
  });
});
