// Table-note text conversions: CSV for source mode and saving, plus pasted grids (TSV, markdown
// pipe tables, CSV). Every path that turns text into rows uses the strict CSV parser: it honors
// quoted newlines (which `rowsToCsv` emits) and rejects malformed input instead of guessing,
// because its result ends up overwriting the table on disk.

/** Longest row length. A loop, not `Math.max(...rows)`: spreading ~150k rows overflows the stack. */
function widestRowLength(rows: string[][]): number {
  let widest = 0;
  for (const row of rows) if (row.length > widest) widest = row.length;
  return widest;
}

export type CsvParseResult =
  | { ok: true; rows: string[][] }
  | { ok: false; error: string };

export function parseCsvForSave(text: string): CsvParseResult {
  const rows: string[][] = [];
  let currentRow: string[] = [];
  let currentCell = '';
  let insideQuotes = false;
  let quotedFieldClosed = false;
  let quoteOpenedOnLine = 1;
  let lineNumber = 1;

  for (let index = 0; index < text.length; index++) {
    const character = text[index];
    if (insideQuotes) {
      if (character === '"') {
        if (text[index + 1] === '"') {
          currentCell += '"';
          index++;
        } else {
          insideQuotes = false;
          quotedFieldClosed = true;
        }
      } else {
        if (character === '\n') lineNumber++;
        currentCell += character;
      }
      continue;
    }
    if (character === ',') {
      currentRow.push(currentCell);
      currentCell = '';
      quotedFieldClosed = false;
    } else if (character === '\n' || character === '\r') {
      if (character === '\r' && text[index + 1] === '\n') index++;
      currentRow.push(currentCell);
      rows.push(currentRow);
      currentRow = [];
      currentCell = '';
      quotedFieldClosed = false;
      lineNumber++;
    } else if (quotedFieldClosed) {
      return { ok: false, error: `CSV line ${lineNumber}: unexpected text after a closing quote.` };
    } else if (character === '"' && currentCell === '') {
      insideQuotes = true;
      quoteOpenedOnLine = lineNumber;
    } else {
      currentCell += character;
    }
  }
  if (insideQuotes) {
    return { ok: false, error: `CSV line ${quoteOpenedOnLine}: unterminated quote.` };
  }
  currentRow.push(currentCell);
  rows.push(currentRow);

  // A trailing newline produces one empty row; it is formatting, not data. `rowsToCsv` always
  // ends with a newline, so a real empty last row of a one-column table survives as its own line.
  const lastRow = rows[rows.length - 1];
  if (rows.length > 1 && lastRow.length === 1 && lastRow[0] === '') rows.pop();

  const columnCount = widestRowLength(rows);
  return {
    ok: true,
    rows: rows.map((row) => [...row, ...Array<string>(columnCount - row.length).fill('')]),
  };
}

/** Always newline-terminated, so `parseCsvForSave(rowsToCsv(rows))` returns `rows` exactly even
 *  when the last row of a one-column table is empty (it would otherwise read as the terminator). */
export function rowsToCsv(rows: string[][]): string {
  if (rows.length === 0) return '';
  return rows
    .map((row) =>
      row
        .map((cell) => {
          if (cell.includes(',') || cell.includes('"') || cell.includes('\n') || cell.includes('\r')) {
            return `"${cell.replace(/"/g, '""')}"`;
          }
          return cell;
        })
        .join(','),
    )
    .join('\n') + '\n';
}

export const defaultTableRows = (): string[][] => Array(5).fill(null).map(() => Array(3).fill(''));

function padRowsToRectangle(rows: string[][]): string[][] {
  const columnCount = widestRowLength(rows);
  return rows.map((row) => [...row, ...Array<string>(columnCount - row.length).fill('')]);
}

function tsvToRows(text: string): string[][] {
  return padRowsToRectangle(text.split(/\r?\n/).map((line) => line.split('\t')));
}

const MARKDOWN_TABLE_SEPARATOR = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;

/** A GFM pipe table: every line has a pipe and the second line is the `|---|---|` separator. */
function markdownTableToRows(text: string): string[][] | null {
  const lines = text.split(/\r?\n/).filter((line) => line.trim().length > 0);
  if (lines.length < 2 || !MARKDOWN_TABLE_SEPARATOR.test(lines[1])) return null;
  if (!lines.every((line) => line.includes('|'))) return null;
  const dataLines = lines.filter((_, index) => index !== 1);
  return padRowsToRectangle(dataLines.map((line) => {
    const inner = line.trim().replace(/^\|/, '').replace(/\|$/, '');
    return inner.split('|').map((cell) => cell.trim());
  }));
}

export type PastedGrid =
  | { kind: 'grid'; rows: string[][] }
  /** Single-line text: belongs in the focused cell as typed text. */
  | { kind: 'not_grid' }
  | { kind: 'invalid'; error: string };

/** Interprets clipboard text pasted into a table. Only text spanning several cells (a tab or a
 *  line break) is a grid; spreadsheet copies end in a newline, which is formatting, not a row. */
export function parsePastedGrid(text: string): PastedGrid {
  const withoutTrailingNewline = text.replace(/(\r?\n)+$/, '');
  if (!withoutTrailingNewline.includes('\t') && !withoutTrailingNewline.includes('\n')) {
    return { kind: 'not_grid' };
  }
  const markdownRows = markdownTableToRows(withoutTrailingNewline);
  if (markdownRows) return { kind: 'grid', rows: markdownRows };
  if (withoutTrailingNewline.includes('\t')) return { kind: 'grid', rows: tsvToRows(withoutTrailingNewline) };
  const parsed = parseCsvForSave(withoutTrailingNewline);
  return parsed.ok
    ? { kind: 'grid', rows: parsed.rows }
    : { kind: 'invalid', error: `Pasted text is not a valid table: ${parsed.error}` };
}

/** Writes `grid` into a copy of `rows` with its top-left corner at (startRow, startColumn),
 *  growing the table where the grid runs past its edge. Cells outside the grid are untouched. */
export function pasteGridIntoRows(
  rows: string[][],
  grid: string[][],
  startRow: number,
  startColumn: number,
): string[][] {
  const gridWidth = widestRowLength(grid);
  const columnCount = Math.max(rows[0]?.length ?? 0, startColumn + gridWidth);
  const rowCount = Math.max(rows.length, startRow + grid.length);
  const next: string[][] = [];
  for (let rowIndex = 0; rowIndex < rowCount; rowIndex++) {
    const existing = rows[rowIndex] ?? [];
    next.push(Array.from({ length: columnCount }, (_, columnIndex) => existing[columnIndex] ?? ''));
  }
  grid.forEach((gridRow, gridRowIndex) => {
    gridRow.forEach((cell, gridColumnIndex) => {
      next[startRow + gridRowIndex][startColumn + gridColumnIndex] = cell;
    });
  });
  return next;
}
