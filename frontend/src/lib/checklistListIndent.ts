// Where list items put their content, so the checklist code mask can tell an indented code block
// (four or more columns past the surrounding block) from a list item that is merely nested.
// Everything here reads lines whose tabs are expanded, so a character is a column.

/** CommonMark: four columns past the containing block is code, or continues a paragraph. */
export const INDENTED_CODE_COLUMNS = 4;
const TAB_STOP_COLUMNS = 4;
/** A list item marker and the gap after it; a marker needs a space or the line end. */
const LIST_MARKER_PATTERN = /^((?:[-*+]|(\d{1,9})[.)]))( +|$)/;

export interface ListMarker {
  /** The number of an ordered item. */
  orderedStart: number | null;
  /** Column its content starts at, from the start of the quoted content. */
  contentColumn: number;
  /** Its content is itself indented code (`-      code`). */
  opensWithCode: boolean;
  /** Nothing follows the marker on its line. */
  isEmpty: boolean;
}

/** `line` with each tab as the spaces up to the next tab stop. */
export function expandTabs(line: string): string {
  if (!line.includes('\t')) return line;
  let expanded = '';
  for (const character of line) {
    expanded += character === '\t' ? ' '.repeat(TAB_STOP_COLUMNS - (expanded.length % TAB_STOP_COLUMNS)) : character;
  }
  return expanded;
}

export function indentColumnsOf(content: string): number {
  return content.length - content.trimStart().length;
}

/** The list marker at `column` in `content`, if any. */
export function listMarkerAt(content: string, column: number): ListMarker | null {
  const match = LIST_MARKER_PATTERN.exec(content.slice(column).trimEnd());
  if (!match) return null;
  const [, marker, orderedStart, gap] = match;
  const markerEnd = column + marker.length;
  // Five or more columns after the marker: one is the gap, the rest indents code.
  const opensWithCode = gap.length > INDENTED_CODE_COLUMNS;
  return {
    orderedStart: orderedStart === undefined ? null : Number(orderedStart),
    contentColumn: gap === '' || opensWithCode ? markerEnd + 1 : markerEnd + gap.length,
    opensWithCode,
    isEmpty: gap === '',
  };
}
