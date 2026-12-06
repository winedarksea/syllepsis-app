import { describe, expect, it } from 'vitest';
import { parseCsvForSave, parsePastedGrid, pasteGridIntoRows, rowsToCsv } from './tableCsv';

describe('parseCsvForSave', () => {
  it('keeps quoted commas, quotes, and newlines inside one cell', () => {
    expect(parseCsvForSave('a,"b,c"\n"multi\nline","say ""hi"""')).toEqual({
      ok: true,
      rows: [['a', 'b,c'], ['multi\nline', 'say "hi"']],
    });
  });

  it('pads ragged rows and ignores a single trailing newline', () => {
    expect(parseCsvForSave('a,b,c\r\nd\r\n')).toEqual({ ok: true, rows: [['a', 'b', 'c'], ['d', '', '']] });
  });

  it('rejects an unterminated quote with its line number', () => {
    expect(parseCsvForSave('ok\nx,"open')).toEqual({ ok: false, error: 'CSV line 2: unterminated quote.' });
  });

  it('rejects text after a closing quote', () => {
    const result = parseCsvForSave('"a"b');
    expect(result.ok).toBe(false);
  });
});

describe('rowsToCsv round trip', () => {
  it('keeps a real empty last row of a one-column table', () => {
    const rows = [['a'], ['']];
    expect(parseCsvForSave(rowsToCsv(rows))).toEqual({ ok: true, rows });
  });

  it('round-trips cells with commas, quotes, and line breaks', () => {
    const rows = [['h1', 'h,2'], ['say "hi"', 'two\nlines']];
    expect(parseCsvForSave(rowsToCsv(rows))).toEqual({ ok: true, rows });
  });

  it('parses a table far larger than the argument-spread limit', () => {
    const text = Array.from({ length: 200_000 }, (_, index) => `r${index},x`).join('\n');
    const result = parseCsvForSave(text);
    expect(result.ok && result.rows.length).toBe(200_000);
  });
});

describe('parsePastedGrid', () => {
  it('treats single-line text as typed cell text', () => {
    expect(parsePastedGrid('just words, with a comma')).toEqual({ kind: 'not_grid' });
    expect(parsePastedGrid('one line\n')).toEqual({ kind: 'not_grid' });
  });

  it('reads spreadsheet TSV and markdown pipe tables', () => {
    expect(parsePastedGrid('a\tb\nc\td\n')).toEqual({ kind: 'grid', rows: [['a', 'b'], ['c', 'd']] });
    expect(parsePastedGrid('| h1 | h2 |\n|---|---|\n| 1 | 2 |')).toEqual({ kind: 'grid', rows: [['h1', 'h2'], ['1', '2']] });
  });

  it('rejects malformed multi-line CSV instead of guessing', () => {
    expect(parsePastedGrid('a,"open\nb').kind).toBe('invalid');
  });
});

describe('pasteGridIntoRows', () => {
  it('fills in from the start cell, grows the table, and leaves other cells alone', () => {
    const rows = [['a', 'b'], ['c', 'd']];
    expect(pasteGridIntoRows(rows, [['X', 'Y'], ['Z', 'W']], 1, 1)).toEqual([
      ['a', 'b', ''],
      ['c', 'X', 'Y'],
      ['', 'Z', 'W'],
    ]);
    expect(rows).toEqual([['a', 'b'], ['c', 'd']]);
  });
});
