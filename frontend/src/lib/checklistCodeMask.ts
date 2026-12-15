// Code masking for the checklist-progress twin (checklistProgress.ts): the core masks the ranges
// pulldown-cmark reports as code, fenced, indented or inline (markdown/dialect.rs
// `mask_code_regions_and_indented_code`). This approximates that parse closely enough for checklist
// lines: fences open and close by line, a line indented four columns past its list item or the
// margin is code unless it continues a paragraph, and an inline code span may run across the lines
// of one paragraph, as CommonMark allows, but not past a blank line or a line that starts a new
// block.
import { expandTabs, INDENTED_CODE_COLUMNS, indentColumnsOf, listMarkerAt } from './checklistListIndent';

/** Any non-whitespace character; it only has to stop the item pattern matching inside code. */
const CODE_MASK_CHARACTER = '█';
/** A fence opener: up to three spaces of indent (or list/quote markup before it), then a run of
 * three or more backticks or tildes. */
const FENCE_OPENING_PATTERN = /^([\s>]*(?:(?:[-*+]|\d+[.)])\s+)?)(`{3,}|~{3,})/;
const BACKTICK = '`';
const INLINE_CODE_RUN_PATTERN = /`+/g;
/** Blockquote markers before a line's content (tabs expanded); each `>` is one level of quoting. */
const QUOTE_PREFIX_PATTERN = /^(?: {0,3}> ?)*/;
const QUOTE_MARKER_PATTERN = /( *)> ?/g;
/** Lines that are a block of their own: ATX heading, thematic break, setext underline. */
const SINGLE_LINE_BLOCK_PATTERN = /^ {0,3}(?:#{1,6}(?:[ \t]|$)|(?:\*[ \t]*){3,}$|(?:-[ \t]*){3,}$|(?:_[ \t]*){3,}$|=+[ \t]*$)/;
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

interface LineLayout {
  quoteDepth: number;
  /** Columns before each quote marker, from the one enclosing it. */
  quoteMarkerIndents: number[];
  /** The line after its quote markers, tabs expanded. */
  content: string;
  indentColumns: number;
}

function layoutOf(line: string): LineLayout {
  const expanded = expandTabs(line);
  const prefix = QUOTE_PREFIX_PATTERN.exec(expanded)?.[0] ?? '';
  const content = expanded.slice(prefix.length);
  const quoteMarkerIndents = [...prefix.matchAll(QUOTE_MARKER_PATTERN)].map((marker) => marker[1].length);
  return { quoteDepth: quoteMarkerIndents.length, quoteMarkerIndents, content, indentColumns: indentColumnsOf(content) };
}

/**
 * Content columns of the list items open at the current line, outermost first, one list per quote
 * depth (a deeper quote has its own; returning to a shallower one finds its list still open).
 */
class OpenListItems {
  private readonly contentColumnsByQuoteDepth: (number[] | undefined)[] = [];

  /** Columns a line's indent has past the innermost item it is inside. */
  columnsPastContainer({ quoteDepth, indentColumns }: LineLayout): number {
    const containers = (this.contentColumnsByQuoteDepth[quoteDepth] ?? []).filter((column) => column <= indentColumns);
    return indentColumns - (containers.at(-1) ?? 0);
  }

  /** A new block starts on this line: items it, or the quote it is in, is not inside end here. */
  closeItemsPast({ quoteDepth, quoteMarkerIndents, indentColumns }: LineLayout) {
    const indents = [...quoteMarkerIndents, indentColumns];
    this.contentColumnsByQuoteDepth.length = quoteDepth + 1;
    for (let depth = 0; depth <= quoteDepth; depth++) {
      this.contentColumnsByQuoteDepth[depth] = (this.contentColumnsByQuoteDepth[depth] ?? []).filter((column) => column <= indents[depth]);
    }
  }

  /** A blank line ends the quotes it is not part of, and items its own quote is not inside. */
  closeItemsPastBlank(blankLine: LineLayout) {
    this.closeItemsPast({ ...blankLine, indentColumns: Infinity });
  }

  /** The innermost item had no content before a blank line, so nothing after it is inside it. */
  closeInnermost(quoteDepth: number) {
    this.contentColumnsByQuoteDepth[quoteDepth]?.pop();
  }

  open(quoteDepth: number, contentColumn: number) {
    (this.contentColumnsByQuoteDepth[quoteDepth] ??= []).push(contentColumn);
  }
}

/** Whether a line ends `group`'s paragraph by starting a list item instead of continuing it. Text
 * quoted less deeply is a lazy continuation of the quoted paragraph. */
function startsListItem(line: LineLayout, group: ParagraphGroup, openItems: OpenListItems): boolean {
  if (openItems.columnsPastContainer(line) >= INDENTED_CODE_COLUMNS) return false;
  const marker = listMarkerAt(line.content, line.indentColumns);
  if (!marker) return false;
  // Inside a list every marker line is a sibling or nested item.
  if (group.startsWithListItem) return true;
  if (marker.isEmpty) return false;
  return marker.orderedStart === null || marker.orderedStart === PARAGRAPH_INTERRUPTING_ORDERED_START;
}

/** The body's lines with code blocks and inline code masked; line count is unchanged. */
export function maskCodeRegionLines(body: string): string[] {
  const lines = body.split('\n');
  const maskedLines = [...lines];
  let openFence: { character: string; length: number } | null = null;
  let paragraph: ParagraphGroup | null = null;
  const openItems = new OpenListItems();
  /** Quote depth of an item whose marker line, just before this one, held nothing else. */
  let emptyItemQuoteDepth: number | null = null;

  const flushParagraph = () => {
    if (!paragraph) return;
    const maskedParagraphLines = maskInlineCode(paragraph.lineIndexes.map((index) => lines[index]).join('\n')).split('\n');
    paragraph.lineIndexes.forEach((lineIndex, position) => { maskedLines[lineIndex] = maskedParagraphLines[position]; });
    paragraph = null;
  };
  /** Opens the list items a block's first line starts, if any. */
  const openItemsStartedBy = (layout: LineLayout) => {
    openItems.closeItemsPast(layout);
    let marker = listMarkerAt(layout.content, layout.indentColumns);
    const startsWithListItem = marker !== null;
    let innermost = marker;
    while (marker) {
      openItems.open(layout.quoteDepth, marker.contentColumn);
      innermost = marker;
      marker = marker.opensWithCode ? null : listMarkerAt(layout.content, marker.contentColumn);
    }
    return { startsWithListItem, opensWithCode: innermost?.opensWithCode ?? false, isEmptyItem: innermost?.isEmpty ?? false };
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
    const layout = layoutOf(line);
    const isBlank = layout.content.trim() === '';
    if (isBlank && emptyItemQuoteDepth !== null) openItems.closeInnermost(emptyItemQuoteDepth);
    emptyItemQuoteDepth = null;
    const enclosingParagraph = paragraph as ParagraphGroup | null;
    // Deeper quoting opens a blockquote, whatever the paragraph before it.
    if (enclosingParagraph && layout.quoteDepth > enclosingParagraph.quoteDepth) flushParagraph();
    // Inside a paragraph such a line continues it instead; the next blank line makes it code.
    if (!isBlank && !paragraph && openItems.columnsPastContainer(layout) >= INDENTED_CODE_COLUMNS) {
      openItems.closeItemsPast(layout);
      maskedLines[lineIndex] = maskText(line);
      return;
    }
    const fence = fenceOpenedBy(line);
    if (fence) {
      flushParagraph();
      openItemsStartedBy(layout);
      openFence = fence;
      maskedLines[lineIndex] = maskText(line);
      return;
    }
    if (isBlank) {
      flushParagraph();
      openItems.closeItemsPastBlank(layout);
      return;
    }
    if (SINGLE_LINE_BLOCK_PATTERN.test(layout.content)) {
      flushParagraph();
      openItems.closeItemsPast(layout);
      maskedLines[lineIndex] = maskInlineCode(line);
      return;
    }
    const currentParagraph = paragraph as ParagraphGroup | null;
    if (currentParagraph && !startsListItem(layout, currentParagraph, openItems)) {
      currentParagraph.lineIndexes.push(lineIndex);
      return;
    }
    flushParagraph();
    const { startsWithListItem, opensWithCode, isEmptyItem } = openItemsStartedBy(layout);
    if (opensWithCode) {
      maskedLines[lineIndex] = maskText(line);
      return;
    }
    if (isEmptyItem) {
      emptyItemQuoteDepth = layout.quoteDepth;
      return;
    }
    paragraph = { lineIndexes: [lineIndex], quoteDepth: layout.quoteDepth, startsWithListItem };
  });
  flushParagraph();
  return maskedLines;
}
