// Code masking for the checklist-progress twin (checklistProgress.ts): the core masks the ranges
// pulldown-cmark reports as fenced code or inline code (markdown/dialect.rs `mask_code_regions`).
// This approximates that parse closely enough for checklist lines: fences open and close by line,
// and an inline code span may run across the lines of one paragraph, as CommonMark allows, but
// not past a blank line or a line that starts a new block.

/** Any non-whitespace character; it only has to stop the item pattern matching inside code. */
const CODE_MASK_CHARACTER = '█';
/** A fence opener: up to three spaces of indent (or list/quote markup before it), then a run of
 * three or more backticks or tildes. */
const FENCE_OPENING_PATTERN = /^([\s>]*(?:(?:[-*+]|\d+[.)])\s+)?)(`{3,}|~{3,})/;
const BACKTICK = '`';
const INLINE_CODE_RUN_PATTERN = /`+/g;
/** Blockquote markers before a line's content; each `>` is one level of quoting. */
const QUOTE_PREFIX_PATTERN = /^(?: {0,3}>[ \t]?)*/;
/** Lines that are a block of their own: ATX heading, thematic break, setext underline. */
const SINGLE_LINE_BLOCK_PATTERN = /^ {0,3}(?:#{1,6}(?:[ \t]|$)|(?:\*[ \t]*){3,}$|(?:-[ \t]*){3,}$|(?:_[ \t]*){3,}$|=+[ \t]*$)/;
/** A list item marker: indent, bullet or ordered number, then content or end of line. */
const LIST_MARKER_PATTERN = /^( *)([-*+]|(\d{1,9})[.)])(?:[ \t]+\S|[ \t]*$)/;
/** CommonMark: indent of four or more is never a new block inside a paragraph. */
const MAX_BLOCK_START_INDENT = 3;
/** CommonMark: an ordered list interrupts a paragraph only when it starts at 1. */
const PARAGRAPH_INTERRUPTING_ORDERED_START = 1;

interface ParagraphGroup {
  lineIndexes: number[];
  quoteDepth: number;
  startsWithListItem: boolean;
}

function maskText(text: string): string {
  return text.replace(/\S/gu, CODE_MASK_CHARACTER);
}

/** Masks inline code spans: a backtick run closes at the next run of the same length (line breaks
 * included, so pass one paragraph at a time); an unclosed run stays literal text. */
function maskInlineCode(text: string): string {
  const runs = [...text.matchAll(INLINE_CODE_RUN_PATTERN)];
  let masked = '';
  let copiedUpTo = 0;
  for (let openingIndex = 0; openingIndex < runs.length; openingIndex++) {
    const opening = runs[openingIndex];
    const closingIndex = runs.findIndex(
      (candidate, index) => index > openingIndex && candidate[0].length === opening[0].length,
    );
    if (closingIndex === -1) continue;
    const closing = runs[closingIndex];
    const spanStart = opening.index ?? 0;
    const spanEnd = (closing.index ?? 0) + closing[0].length;
    masked += text.slice(copiedUpTo, spanStart) + maskText(text.slice(spanStart, spanEnd));
    copiedUpTo = spanEnd;
    openingIndex = closingIndex;
  }
  return masked + text.slice(copiedUpTo);
}

/** The fence a line opens, if any. A backtick fence's info string may not contain a backtick
 * (CommonMark), so "```foo``` text" is a paragraph with inline code, not a fence. */
function fenceOpenedBy(line: string): { character: string; length: number } | null {
  const opening = FENCE_OPENING_PATTERN.exec(line);
  if (!opening) return null;
  const fenceCharacter = opening[2][0];
  if (fenceCharacter === BACKTICK && line.slice(opening[0].length).includes(BACKTICK)) return null;
  return { character: fenceCharacter, length: opening[2].length };
}

function quoteDepthAndContent(line: string): { quoteDepth: number; content: string } {
  const prefix = QUOTE_PREFIX_PATTERN.exec(line)?.[0] ?? '';
  return { quoteDepth: [...prefix].filter((character) => character === '>').length, content: line.slice(prefix.length) };
}

function isListItemLine(line: string): boolean {
  return LIST_MARKER_PATTERN.test(quoteDepthAndContent(line).content);
}

/** Whether `line` ends `group`'s paragraph by starting a new block instead of continuing it. */
function startsNewBlock(line: string, group: ParagraphGroup): boolean {
  const { quoteDepth, content } = quoteDepthAndContent(line);
  // Deeper quoting opens a blockquote; shallower is a lazy continuation of the quoted paragraph.
  if (quoteDepth > group.quoteDepth) return true;
  const listMarker = LIST_MARKER_PATTERN.exec(content);
  if (!listMarker) return false;
  // Inside a list every marker line is a sibling or nested item.
  if (group.startsWithListItem) return true;
  const markerIndent = listMarker[1].length;
  const orderedStart = listMarker[3];
  if (markerIndent > MAX_BLOCK_START_INDENT) return false;
  return orderedStart === undefined || Number(orderedStart) === PARAGRAPH_INTERRUPTING_ORDERED_START;
}

/** The body's lines with fenced blocks and inline code masked; line count is unchanged. */
export function maskCodeRegionLines(body: string): string[] {
  const lines = body.split('\n');
  const maskedLines = [...lines];
  let openFence: { character: string; length: number } | null = null;
  let paragraph: ParagraphGroup | null = null;

  const flushParagraph = () => {
    if (!paragraph) return;
    const maskedParagraphLines = maskInlineCode(paragraph.lineIndexes.map((index) => lines[index]).join('\n')).split('\n');
    paragraph.lineIndexes.forEach((lineIndex, position) => { maskedLines[lineIndex] = maskedParagraphLines[position]; });
    paragraph = null;
  };
  const startParagraph = (lineIndex: number) => {
    paragraph = {
      lineIndexes: [lineIndex],
      quoteDepth: quoteDepthAndContent(lines[lineIndex]).quoteDepth,
      startsWithListItem: isListItemLine(lines[lineIndex]),
    };
  };

  lines.forEach((line, lineIndex) => {
    if (openFence) {
      maskedLines[lineIndex] = maskText(line);
      const closing = line.trim();
      const closesFence = closing.length >= openFence.length
        && [...closing].every((character) => character === openFence?.character);
      if (closesFence) openFence = null;
      return;
    }
    const fence = fenceOpenedBy(line);
    if (fence) {
      flushParagraph();
      openFence = fence;
      maskedLines[lineIndex] = maskText(line);
      return;
    }
    const { content } = quoteDepthAndContent(line);
    if (content.trim() === '') {
      flushParagraph();
      return;
    }
    if (SINGLE_LINE_BLOCK_PATTERN.test(content)) {
      flushParagraph();
      maskedLines[lineIndex] = maskInlineCode(line);
      return;
    }
    const currentParagraph = paragraph as ParagraphGroup | null;
    if (currentParagraph && !startsNewBlock(line, currentParagraph)) {
      currentParagraph.lineIndexes.push(lineIndex);
      return;
    }
    flushParagraph();
    startParagraph(lineIndex);
  });
  flushParagraph();
  return maskedLines;
}
