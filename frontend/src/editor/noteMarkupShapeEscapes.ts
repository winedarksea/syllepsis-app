// Escapes for text shaped like markup that is not a single special character: block markers at the
// start of a line (`# `, `- `, `+ `, `* `, `1. `, `> `, a fence, a `| a |` table row) and
// link-shaped text (`[a](b)`). Lexical's export writes such text bare, so a paragraph reading `- x`
// re-imported as a list. These escapes are always applied (not searched for), since the shape
// alone decides the import; the round-trip oracle still checks the result.
//
// A line starts at the first text of a top-level paragraph and after every line break, except in
// quotes, whose export prefixes each line with `> `. Only the leading run of text exported without
// tags can form a marker (a bold node opens with `**`), and that run may span several text nodes
// (`1` then a differently styled `. x`). The marker is escaped by a backslash before its first
// punctuation character after leading whitespace and digits (`\# `, `\- `, `1\. `, `\| a |`,
// `` \``` ``), in whichever node holds it; import's unescaping drops it again (per character).
// A table row needs more than its own line to import as a table: the `|---|` separator on the next
// line, or a table it is tight against, which it would join.
//
// In link-shaped text (where the note link import pattern matches the text exported under the same
// tags) the `(` after `]` is escaped (`[a]\(b)`): the pattern may start at any `[`, so escaping
// the `[` alone does not stop a match beginning just after it.

import { $isLineBreakNode, $isParagraphNode, $isRootNode, $isTextNode } from 'lexical';
import type { LexicalNode, TextNode } from 'lexical';
import type { ElementTransformer, MultilineElementTransformer, Transformer } from '@lexical/markdown';
import { $isQuoteNode } from '@lexical/rich-text';
import { $isPipeTableNode } from './nodes/PipeTableNode';
import { blockSeparatorPrefix, isEmptyParagraphBlock } from './noteParagraphSpacing';
import { markdownFormatMaskFor } from './noteRoundTripOracle';
import { PIPE_TABLE_ROW, PIPE_TABLE_SEPARATOR } from './pipeTableSyntax';
import { NOTE_LINK_TRANSFORMER } from './noteLinkMarkdownTransformer';

const BACKSLASH_ESCAPABLE_ASCII_PUNCTUATION = /[!-/:-@[-`{-~]/;
const LEADING_WHITESPACE_OR_DIGIT = /[\s\d]/;
/** Lexical exports whitespace-only formatted text without tags. */
const WHITESPACE_ONLY = /^\s*$/;

/** Positions of the node's text to backslash-escape. `hasMarkupShape` is also true for a
 *  line-start marker no escape inside the line's text can break; such a block needs the oracle. */
export interface MarkupShapeEscapes {
  escapedIndexes: ReadonlySet<number>;
  hasMarkupShape: boolean;
}

/** What the escapes need to know about a transformer set; build once per set. */
export interface MarkupShapeContext {
  /** Start patterns of the block transformers: a line matching one imports as that block. */
  blockStartPatterns: readonly RegExp[];
  /** The note link import pattern (global), or null when links are not imported. */
  linkImportPattern: RegExp | null;
  markdownFormatMask: number;
}

function blockStartPatterns(transformers: Transformer[]): RegExp[] {
  return transformers.flatMap((transformer) => {
    if (transformer.type === 'element') return [(transformer as ElementTransformer).regExp];
    if (transformer.type === 'multiline-element') return [(transformer as MultilineElementTransformer).regExpStart];
    return [];
  });
}

export function markupShapeContextFor(transformers: Transformer[]): MarkupShapeContext {
  const linkImportRegExp = transformers.includes(NOTE_LINK_TRANSFORMER)
    ? NOTE_LINK_TRANSFORMER.importRegExp ?? NOTE_LINK_TRANSFORMER.regExp
    : null;
  return {
    blockStartPatterns: blockStartPatterns(transformers),
    linkImportPattern: linkImportRegExp === null ? null : new RegExp(linkImportRegExp.source, 'g'),
    markdownFormatMask: markdownFormatMaskFor(transformers),
  };
}

function isEmptyTextNode(node: LexicalNode): boolean {
  return $isTextNode(node) && node.getTextContent() === '';
}

/** True for a text node Lexical exports as its bare text, with no tags around it. */
function isExportedWithoutTags(node: LexicalNode, context: MarkupShapeContext): node is TextNode {
  if (!$isTextNode(node)) return false;
  if ((node.getFormat() & context.markdownFormatMask) === 0) return true;
  return !node.hasFormat('code') && WHITESPACE_ONLY.test(node.getTextContent());
}

function isTopLevelParagraph(node: LexicalNode | null): boolean {
  return node !== null && $isParagraphNode(node) && $isRootNode(node.getParent());
}

function $previousNonEmptySibling(node: LexicalNode): LexicalNode | null {
  let previous = node.getPreviousSibling();
  while (previous !== null && isEmptyTextNode(previous)) previous = previous.getPreviousSibling();
  return previous;
}

/** True when the export of `node` begins a line of raw markdown. Must run in a read. */
function $startsRawLine(node: TextNode): boolean {
  const parent = node.getParent();
  if (parent === null || parent.isInline() || $isQuoteNode(parent)) return false;
  const previous = $previousNonEmptySibling(node);
  if (previous !== null) return $isLineBreakNode(previous);
  return isTopLevelParagraph(parent);
}

/** The text of the siblings from `node` up to the next line break. */
function $lineTextFrom(node: LexicalNode): string {
  let lineText = '';
  for (let sibling: LexicalNode | null = node; sibling !== null && !$isLineBreakNode(sibling); sibling = sibling.getNextSibling()) {
    lineText += sibling.getTextContent();
  }
  return lineText;
}

/** Index of the character whose escape breaks a line-start marker, or -1. */
function markerEscapeIndex(text: string): number {
  let index = 0;
  while (index < text.length && LEADING_WHITESPACE_OR_DIGIT.test(text[index])) index++;
  return index < text.length && BACKSLASH_ESCAPABLE_ASCII_PUNCTUATION.test(text[index]) ? index : -1;
}

/** True when the table-row-shaped line starting at `lineStart` would import as (part of) a table:
 *  the next raw line is a separator, or the line is tight after a table. Where the next raw line
 *  lies in a block tight after this one, or this line ends a non-paragraph block, the next line is
 *  assumed to be a separator: escaping there is harmless and that line's export is not known here. */
function $pipeRowWouldImportAsTable(lineStart: TextNode): boolean {
  const parent = lineStart.getParentOrThrow();
  const startsParagraph = isTopLevelParagraph(parent) && $previousNonEmptySibling(lineStart) === null;
  if (startsParagraph) {
    const previousBlock = parent.getPreviousSibling();
    if (previousBlock !== null && $isPipeTableNode(previousBlock) && blockSeparatorPrefix(parent) === '') return true;
  }
  let lineEnd = lineStart.getNextSibling();
  while (lineEnd !== null && !$isLineBreakNode(lineEnd)) lineEnd = lineEnd.getNextSibling();
  if (lineEnd !== null) {
    const nextLineStart = lineEnd.getNextSibling();
    return PIPE_TABLE_SEPARATOR.test(nextLineStart === null ? '' : $lineTextFrom(nextLineStart));
  }
  if (!isTopLevelParagraph(parent)) return true;
  const nextBlock = parent.getNextSibling();
  if (nextBlock === null || isEmptyParagraphBlock(nextBlock)) return false;
  return blockSeparatorPrefix(nextBlock) === '';
}

/** Line-start marker escape for `node`: its index in the node's text (or -1), and whether the
 *  line has a marker no escape in its leading untagged run can break. */
function $lineStartMarkerEscape(node: TextNode, context: MarkupShapeContext): { index: number; unescapable: boolean } {
  const none = { index: -1, unescapable: false };
  if (!isExportedWithoutTags(node, context)) return none;
  // Walk back to the line start through the leading untagged run; anything else before `node` on
  // this line means its text does not start the line's export.
  let lineStart: TextNode = node;
  let offsetInRun = 0;
  for (let previous = node.getPreviousSibling(); previous !== null && !$isLineBreakNode(previous); previous = previous.getPreviousSibling()) {
    if (!isExportedWithoutTags(previous, context)) return none;
    offsetInRun += previous.getTextContent().length;
    lineStart = previous;
  }
  if (!$startsRawLine(lineStart)) return none;
  const lineText = $lineTextFrom(lineStart);
  const startsOtherBlock = context.blockStartPatterns.some((pattern) => pattern !== PIPE_TABLE_ROW && pattern.test(lineText));
  const startsTable = !startsOtherBlock
    && context.blockStartPatterns.includes(PIPE_TABLE_ROW)
    && PIPE_TABLE_ROW.test(lineText)
    && $pipeRowWouldImportAsTable(lineStart);
  if (!startsOtherBlock && !startsTable) return none;
  let runText = '';
  for (let sibling: LexicalNode | null = lineStart; sibling !== null && isExportedWithoutTags(sibling, context); sibling = sibling.getNextSibling()) {
    runText += sibling.getTextContent();
  }
  const runEscapeIndex = markerEscapeIndex(runText);
  if (runEscapeIndex === -1) return { index: -1, unescapable: true };
  const indexInNode = runEscapeIndex - offsetInRun;
  return indexInNode >= 0 && indexInNode < node.getTextContent().length ? { index: indexInNode, unescapable: false } : none;
}

/** Adds the `(` of every link shape in the text Lexical exports with `node` under the same tags.
 *  Import splits text by its tags first and runs the link pattern on each piece. */
function $addLinkShapeEscapes(node: TextNode, context: MarkupShapeContext, escapedIndexes: Set<number>): void {
  if (context.linkImportPattern === null) return;
  const format = node.getFormat() & context.markdownFormatMask;
  const hasSameTags = (sibling: LexicalNode | null): sibling is TextNode =>
    $isTextNode(sibling) && (sibling.getFormat() & context.markdownFormatMask) === format;
  let textBefore = '';
  for (let sibling = node.getPreviousSibling(); hasSameTags(sibling); sibling = sibling.getPreviousSibling()) {
    textBefore = sibling.getTextContent() + textBefore;
  }
  let textAfter = '';
  for (let sibling = node.getNextSibling(); hasSameTags(sibling); sibling = sibling.getNextSibling()) {
    textAfter += sibling.getTextContent();
  }
  const text = node.getTextContent();
  for (const match of (textBefore + text + textAfter).matchAll(context.linkImportPattern)) {
    // `[`, the link text, `]`, then the `(` to escape.
    const parenthesisIndex = match.index + match[1].length + 2 - textBefore.length;
    if (parenthesisIndex >= 0 && parenthesisIndex < text.length) escapedIndexes.add(parenthesisIndex);
  }
}

/** The escapes for a text node that is not inline code. Must run in a read. */
export function $markupShapeEscapes(node: TextNode, context: MarkupShapeContext): MarkupShapeEscapes {
  const escapedIndexes = new Set<number>();
  const marker = $lineStartMarkerEscape(node, context);
  if (marker.index !== -1) escapedIndexes.add(marker.index);
  $addLinkShapeEscapes(node, context, escapedIndexes);
  return {
    escapedIndexes,
    hasMarkupShape: escapedIndexes.size > 0 || marker.unescapable,
  };
}
