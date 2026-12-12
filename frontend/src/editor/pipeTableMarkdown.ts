// GFM pipe table <-> grid rows, for the edit-mode table editor (PipeTableNode). Cells hold their
// markdown source (inline formatting and `\|` escapes stay as typed), so parsing never decodes
// anything the serializer would have to guess back. The serializer only escapes a bare `|` a user
// typed into a cell, which would otherwise split the cell into two columns.

import { PIPE_TABLE_SEPARATOR } from './pipeTableSyntax';
import { HEADER_ROW_INDEX } from './tableGridOperations';

export type PipeTableColumnAlignment = 'none' | 'left' | 'center' | 'right';

export interface PipeTable {
  /** rows[0] is the header row. Every row has `alignments.length` cells. */
  rows: string[][];
  alignments: PipeTableColumnAlignment[];
}

const SEPARATOR_LINE_INDEX = 1;
const MINIMUM_TABLE_LINES = 2;
const ESCAPE_CHARACTER = '\\';
const CELL_SEPARATOR = '|';
// Grid cells are single-line inputs, but a paste (CSV with quoted newlines) can still carry a
// line break; a raw newline would end the table, so it is written as the GFM in-cell break.
const LINE_BREAK_IN_CELL = /\r?\n/g;
const CELL_LINE_BREAK_MARKUP = '<br>';

/** Splits a table line into raw cell sources, honoring `\x` escapes as GFM does: a backslash
 *  makes the next character literal, so `\|` stays inside the cell. Leading and trailing outer
 *  pipes are optional. Cells are trimmed. */
function splitTableLineIntoCells(line: string): string[] {
  let text = line.trim();
  if (text.startsWith(CELL_SEPARATOR)) text = text.slice(1);
  const cells: string[] = [];
  let currentCell = '';
  let lineEndedWithSeparator = false;
  for (let index = 0; index < text.length; index++) {
    const character = text[index];
    lineEndedWithSeparator = false;
    if (character === ESCAPE_CHARACTER && index + 1 < text.length) {
      currentCell += character + text[index + 1];
      index++;
    } else if (character === CELL_SEPARATOR) {
      cells.push(currentCell.trim());
      currentCell = '';
      lineEndedWithSeparator = true;
    } else {
      currentCell += character;
    }
  }
  if (!lineEndedWithSeparator) cells.push(currentCell.trim());
  return cells;
}

function alignmentOfSeparatorCell(cell: string): PipeTableColumnAlignment {
  const startsWithColon = cell.startsWith(':');
  const endsWithColon = cell.endsWith(':');
  if (startsWithColon && endsWithColon) return 'center';
  if (startsWithColon) return 'left';
  if (endsWithColon) return 'right';
  return 'none';
}

const SEPARATOR_CELL_FOR_ALIGNMENT: Record<PipeTableColumnAlignment, string> = {
  none: '---',
  left: ':---',
  center: ':---:',
  right: '---:',
};

/** Escapes bare pipes a user typed; existing `\x` escape pairs are kept as they are. */
function cellSourceForMarkdown(cell: string): string {
  const singleLine = cell.replace(LINE_BREAK_IN_CELL, CELL_LINE_BREAK_MARKUP).trim();
  let escaped = '';
  for (let index = 0; index < singleLine.length; index++) {
    const character = singleLine[index];
    if (character === ESCAPE_CHARACTER && index + 1 < singleLine.length) {
      escaped += character + singleLine[index + 1];
      index++;
    } else if (character === CELL_SEPARATOR) {
      escaped += ESCAPE_CHARACTER + CELL_SEPARATOR;
    } else {
      escaped += character;
    }
  }
  return escaped;
}

function tableLine(cells: string[]): string {
  return `| ${cells.join(' | ')} |`;
}

/** Normalized GFM for a table. The grid is padded to a rectangle, so extra cells from a ragged
 *  source row become a real (header-less) column instead of being dropped. */
export function serializePipeTable(table: PipeTable): string {
  const lines = [
    tableLine(table.rows[HEADER_ROW_INDEX].map(cellSourceForMarkdown)),
    tableLine(table.alignments.map((alignment) => SEPARATOR_CELL_FOR_ALIGNMENT[alignment])),
    ...table.rows.slice(HEADER_ROW_INDEX + 1).map((row) => tableLine(row.map(cellSourceForMarkdown))),
  ];
  return lines.join('\n');
}

function tablesAreEqual(first: PipeTable, second: PipeTable): boolean {
  return JSON.stringify(first) === JSON.stringify(second);
}

function parseWithoutRoundTripCheck(markdown: string): PipeTable | null {
  // Trailing blank lines (a newline typed at the end of the Source view) are not rows; parsing
  // them would add an empty row the next grid edit writes into the note.
  const lines = markdown.split('\n');
  while (lines.length > 0 && lines[lines.length - 1].trim() === '') lines.pop();
  if (lines.length < MINIMUM_TABLE_LINES) return null;
  const separatorLine = lines[SEPARATOR_LINE_INDEX];
  if (!PIPE_TABLE_SEPARATOR.test(separatorLine)) return null;
  const headerCells = splitTableLineIntoCells(lines[HEADER_ROW_INDEX]);
  const separatorCells = splitTableLineIntoCells(separatorLine);
  // GFM only treats the lines as a table when header and separator agree on the column count.
  if (headerCells.length !== separatorCells.length) return null;
  const sourceRows = [headerCells, ...lines.slice(SEPARATOR_LINE_INDEX + 1).map(splitTableLineIntoCells)];
  let columnCount = headerCells.length;
  for (const row of sourceRows) if (row.length > columnCount) columnCount = row.length;
  const rows = sourceRows.map((row) => [...row, ...Array<string>(columnCount - row.length).fill('')]);
  const alignments = [
    ...separatorCells.map(alignmentOfSeparatorCell),
    ...Array<PipeTableColumnAlignment>(columnCount - separatorCells.length).fill('none'),
  ];
  return { rows, alignments };
}

/** The grid for a pipe table's source, or null when the source is not a table the serializer can
 *  write back with the same cells (that block then stays in the raw source view, so a grid edit
 *  can never silently restructure it). */
export function parsePipeTable(markdown: string): PipeTable | null {
  const table = parseWithoutRoundTripCheck(markdown);
  if (!table) return null;
  const reparsed = parseWithoutRoundTripCheck(serializePipeTable(table));
  return reparsed && tablesAreEqual(table, reparsed) ? table : null;
}
