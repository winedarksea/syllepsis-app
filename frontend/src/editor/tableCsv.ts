// Strict CSV parsing for saving a table typed in source mode. Unlike the lenient per-line parser
// used for paste and mode switches, this one honors quoted newlines (which `rowsToCsv` emits) and
// rejects malformed input instead of guessing, because its result overwrites the table on disk.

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

  // A trailing newline produces one empty row; it is formatting, not data.
  const lastRow = rows[rows.length - 1];
  if (rows.length > 1 && lastRow.length === 1 && lastRow[0] === '') rows.pop();

  const columnCount = Math.max(...rows.map((row) => row.length));
  return {
    ok: true,
    rows: rows.map((row) => [...row, ...Array<string>(columnCount - row.length).fill('')]),
  };
}
