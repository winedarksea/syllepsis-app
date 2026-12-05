import { describe, expect, it } from 'vitest';
import { parseCsvForSave } from './tableCsv';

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
