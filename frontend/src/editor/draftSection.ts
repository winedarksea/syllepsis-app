// Markdown structure for "Compare with draft" in Source mode, read line by line:
// - the heading section around a position: from the nearest ATX heading at or above it (included)
//   to the next heading of the same or a higher level, or from the top when no heading is above;
// - the end of the block holding a position, where an inserted passage can stand as its own block
//   without landing inside a fenced code block (where its link would be dead code text) or between
//   the items of a list.
// Lines inside fenced code are never headings, list items or blank-line breaks.

const ATX_HEADING_LINE = /^ {0,3}(#{1,6})(?:[ \t]|$)/;
const CODE_FENCE_LINE = /^ {0,3}(`{3,}|~{3,})/;
const LIST_ITEM_LINE = /^ {0,3}(?:[-*+]|\d{1,9}[.)])(?:[ \t]|$)/;
/** Indented enough to continue a list item's content after a blank line. */
const LIST_CONTINUATION_LINE = /^(?: {2,}|\t)\S/;

interface HeadingLine {
  start: number;
  level: number;
}

interface MarkdownLines {
  lines: string[];
  /** Offset of each line's first character. */
  starts: number[];
  /** Whether each line belongs to a fenced code block, its fences included. */
  fenced: boolean[];
}

function markdownLines(markdown: string): MarkdownLines {
  const lines = markdown.split('\n');
  const starts: number[] = [];
  const fenced: boolean[] = [];
  let openFence: string | null = null;
  let lineStart = 0;
  for (const line of lines) {
    starts.push(lineStart);
    const fence = CODE_FENCE_LINE.exec(line)?.[1];
    const opensOrCloses = fence !== undefined
      && (openFence === null || (fence[0] === openFence[0] && fence.length >= openFence.length));
    fenced.push(openFence !== null || opensOrCloses);
    if (opensOrCloses) openFence = openFence === null ? fence : null;
    lineStart += line.length + 1;
  }
  return { lines, starts, fenced };
}

function headingLines({ lines, starts, fenced }: MarkdownLines): HeadingLine[] {
  return lines.flatMap((line, index) => {
    const heading = fenced[index] ? null : ATX_HEADING_LINE.exec(line);
    return heading ? [{ start: starts[index], level: heading[1].length }] : [];
  });
}

/** `[start, end)` of the section holding `index`, trailing blank lines left out. */
export function markdownSectionAround(markdown: string, index: number): { start: number; end: number } {
  const headings = headingLines(markdownLines(markdown));
  const owning = headings.filter((heading) => heading.start <= index).at(-1) ?? null;
  const start = owning?.start ?? 0;
  const next = headings.find((heading) => heading.start > start
    && (owning === null || heading.level <= owning.level));
  let end = next?.start ?? markdown.length;
  while (end > Math.max(start, index) && /\s/.test(markdown[end - 1])) end -= 1;
  return { start, end };
}

function lineIndexAt(starts: number[], index: number): number {
  let lineIndex = 0;
  while (lineIndex + 1 < starts.length && starts[lineIndex + 1] <= index) lineIndex += 1;
  return lineIndex;
}

/** Whether the run of lines holding `lineIndex` (blank lines included while list items continue)
 * belongs to a list, so a blank line inside it is not the place for a passage. */
function isInList({ lines, fenced }: MarkdownLines, lineIndex: number): boolean {
  for (let index = lineIndex; index >= 0; index--) {
    if (fenced[index]) continue;
    if (LIST_ITEM_LINE.test(lines[index])) return true;
    const isBlank = lines[index].trim() === '';
    // A paragraph that neither is nor continues a list item ends the search upward.
    if (!isBlank && !LIST_CONTINUATION_LINE.test(lines[index]) && (index === 0 || lines[index - 1].trim() === '')) return false;
  }
  return false;
}

/**
 * The end of the markdown block holding `index` (just after its last character): the line before
 * the next blank line, the closing fence of a fenced code block, or the end of a whole list.
 */
export function markdownBlockEnd(markdown: string, index: number): number {
  const structure = markdownLines(markdown);
  const { lines, starts, fenced } = structure;
  const caretLine = lineIndexAt(starts, index);
  const inList = isInList(structure, caretLine);
  const endOfLineBefore = (lineIndex: number) => Math.max(0, starts[lineIndex] - 1);
  for (let lineIndex = caretLine; lineIndex < lines.length; lineIndex++) {
    if (fenced[lineIndex]) {
      // Code that starts right under a paragraph is a block of its own (unless in a list item).
      if (lineIndex > caretLine && !fenced[lineIndex - 1] && !inList) return endOfLineBefore(lineIndex);
      continue;
    }
    const isBlank = lines[lineIndex].trim() === '';
    if (!isBlank) {
      // Text right after a closing fence starts a new block.
      if (lineIndex > caretLine && fenced[lineIndex - 1] && !inList) return endOfLineBefore(lineIndex);
      continue;
    }
    const nextTextLine = lines.findIndex((line, later) => later > lineIndex && line.trim() !== '');
    if (nextTextLine < 0) return endOfLineBefore(lineIndex);
    const listGoesOn = inList && (LIST_ITEM_LINE.test(lines[nextTextLine]) || LIST_CONTINUATION_LINE.test(lines[nextTextLine]));
    if (!listGoesOn) return endOfLineBefore(lineIndex);
    lineIndex = nextTextLine - 1;
  }
  return markdown.length;
}
