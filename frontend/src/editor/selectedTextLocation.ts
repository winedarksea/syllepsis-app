// Finds where text selected in Edit or Read mode sits in the note's markdown. Those modes show
// rendered text, so a selection carries no offsets into the stored body: it is located by its
// exact characters. Whitespace may differ (a rendered paragraph break is "\n" or "\n\n"), and a
// line's block marker ("## ", "> ", "- ", "1. ") is not part of the rendered text, so both are
// allowed for; anything else (bold markers, link syntax) must match exactly. When the text occurs
// more than once the caller asks which one is meant instead of guessing.

/** A UTF-16 range in the note body. */
export interface BodyTextRange {
  start: number;
  end: number;
}

// Markdown block markers that rendering hides at the start of a line.
const BLOCK_MARKER_SOURCE = String.raw`(?:#{1,6}[ \t]+|>[ \t]?|[-*+][ \t]+|\d+[.)][ \t]+)`;
const LINE_START_BLOCK_MARKER = new RegExp(String.raw`^[ \t]*${BLOCK_MARKER_SOURCE}$`);

function escapeForRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/** A pattern matching `selectedText` in markdown: whitespace runs are flexible, and a run holding
 *  a line break may be followed by a hidden block marker. */
function selectionPattern(selectedText: string): RegExp {
  const pieces = selectedText.trim().split(/(\s+)/);
  const source = pieces.map((piece, index) => {
    const isWhitespaceRun = index % 2 === 1;
    if (!isWhitespaceRun) return escapeForRegExp(piece);
    return piece.includes('\n') ? String.raw`\s+${BLOCK_MARKER_SOURCE}?` : String.raw`\s+`;
  }).join('');
  return new RegExp(source, 'g');
}

/** Widen a match back to its line start when only a block marker precedes it there and the match
 *  runs to the end of that line (or past it), so an extracted heading or list item takes its
 *  marker with it. A match inside a heading's text leaves the marker alone. */
function includeLeadingBlockMarker(body: string, matchStart: number, matchEnd: number): number {
  const lineStart = body.lastIndexOf('\n', matchStart - 1) + 1;
  const runsToLineEnd = matchEnd === body.length || body.slice(matchStart, matchEnd + 1).includes('\n');
  return runsToLineEnd && LINE_START_BLOCK_MARKER.test(body.slice(lineStart, matchStart)) ? lineStart : matchStart;
}

/** Every place `selectedText` occurs in `body`, in order. Empty when the selection is blank or
 *  is not in the markdown as typed (e.g. it spans bold or link syntax). */
export function locateSelectedTextInBody(body: string, selectedText: string): BodyTextRange[] {
  if (!selectedText.trim()) return [];
  const ranges: BodyTextRange[] = [];
  for (const match of body.matchAll(selectionPattern(selectedText))) {
    const end = match.index + match[0].length;
    ranges.push({ start: includeLeadingBlockMarker(body, match.index, end), end });
  }
  return ranges;
}
