import { describe, expect, it } from 'vitest';
import { parsePipeTable, serializePipeTable } from './pipeTableMarkdown';

describe('pipe table markdown codec', () => {
  it('round-trips header, alignment row and cells', () => {
    const source = [
      '| Name | Left | Center | Right |',
      '| --- | :--- | :---: | ---: |',
      '| a | **b** | `c` | [d](http://x.y) |',
    ].join('\n');
    const table = parsePipeTable(source);
    expect(table).toEqual({
      rows: [['Name', 'Left', 'Center', 'Right'], ['a', '**b**', '`c`', '[d](http://x.y)']],
      alignments: ['none', 'left', 'center', 'right'],
    });
    expect(serializePipeTable(table!)).toBe(source);
  });

  it('trims cells and normalizes spacing and optional outer pipes on serialize', () => {
    const table = parsePipeTable('|a|  b  |\n:-:|--');
    expect(table).toEqual({ rows: [['a', 'b']], alignments: ['center', 'none'] });
    expect(serializePipeTable(table!)).toBe('| a | b |\n| :---: | --- |');
  });

  it('keeps escaped pipes inside their cell', () => {
    const source = '| A | B |\n| --- | --- |\n| x \\| y | \\\\ |';
    const table = parsePipeTable(source);
    expect(table?.rows[1]).toEqual(['x \\| y', '\\\\']);
    expect(serializePipeTable(table!)).toBe(source);
  });

  it('escapes a bare pipe typed into a cell so it cannot split the column', () => {
    const serialized = serializePipeTable({ rows: [['h'], ['a|b']], alignments: ['none'] });
    expect(serialized).toBe('| h |\n| --- |\n| a\\|b |');
    expect(parsePipeTable(serialized)?.rows[1]).toEqual(['a\\|b']);
  });

  it('writes a line break inside a cell as <br> so it cannot end the table', () => {
    const serialized = serializePipeTable({ rows: [['h'], ['one\ntwo']], alignments: ['none'] });
    expect(serialized).toBe('| h |\n| --- |\n| one<br>two |');
  });

  it('pads too-short rows and keeps the extra cells of too-long rows', () => {
    const source = '| A | B |\n| --- | ---: |\n| 1 |\n| 1 | 2 | 3 |';
    const table = parsePipeTable(source);
    expect(table).toEqual({
      rows: [['A', 'B', ''], ['1', '', ''], ['1', '2', '3']],
      alignments: ['none', 'right', 'none'],
    });
    expect(serializePipeTable(table!)).toBe('| A | B |  |\n| --- | ---: | --- |\n| 1 |  |  |\n| 1 | 2 | 3 |');
    expect(parsePipeTable(serializePipeTable(table!))).toEqual(table);
  });

  it('ignores trailing blank lines instead of parsing them as an empty row', () => {
    const table = parsePipeTable('| a | b |\n| --- | --- |\n| 1 | 2 |\n\n  \n');
    expect(table?.rows).toEqual([['a', 'b'], ['1', '2']]);
    expect(serializePipeTable(table!)).toBe('| a | b |\n| --- | --- |\n| 1 | 2 |');
  });

  it('returns null for text that is not a table it can round-trip', () => {
    expect(parsePipeTable('| only a header |')).toBeNull();
    expect(parsePipeTable('| a | b |\n| not a separator |')).toBeNull();
    // Header and separator disagree on the column count: GFM does not render this as a table.
    expect(parsePipeTable('| a | b |\n| --- |')).toBeNull();
  });
});
