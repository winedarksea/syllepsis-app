// Escapes for plain text shaped like markup that is not a single special character: block markers
// at the start of a line (`# `, `- `, `+ `, `* `, `1. `, `> `, a fence, a `| a |` table row) and
// link-shaped text (`[a](b)`). Lexical's export writes such text bare, so a paragraph reading
// `- x` re-imported as a list. These escapes are always applied (not searched for), since the
// shape alone decides the import; the round-trip oracle still checks the result.
//
// A line starts at the first text of a top-level paragraph and after every line break, except in
// quotes, whose export prefixes each line with `> `. The marker is escaped by a backslash before
// its first punctuation character after leading whitespace and digits (`\# `, `\- `, `1\. `,
// `\| a |`, `` \``` ``), which import's unescaping drops again. In link-shaped text the `(` after
// `]` is escaped (`[a]\(b)`): escaping the `[` does not help, as Lexical's link matcher ignores
// backslashes and would import `\[a](b)` as a backslash and a link.

import { $isLineBreakNode, $isParagraphNode, $isRootNode, $isTextNode } from 'lexical';
import type { LexicalNode, TextNode } from 'lexical';
import type { ElementTransformer, MultilineElementTransformer, Transformer } from '@lexical/markdown';
import { $isQuoteNode } from '@lexical/rich-text';

const BACKSLASH_ESCAPABLE_ASCII_PUNCTUATION = /[!-/:-@[-`{-~]/;
const LEADING_WHITESPACE_OR_DIGIT = /[\s\d]/;

/** Positions of the node's text to backslash-escape. `hasMarkupShape` is also true for a
 *  line-start marker no escape inside this node can break; such a block needs the oracle. */
export interface MarkupShapeEscapes {
  escapedIndexes: ReadonlySet<number>;
  hasMarkupShape: boolean;
}

/** The start patterns of the block transformers: a line matching one imports as that block. */
export function blockStartPatterns(transformers: Transformer[]): RegExp[] {
  return transformers.flatMap((transformer) => {
    if (transformer.type === 'element') return [(transformer as ElementTransformer).regExp];
    if (transformer.type === 'multiline-element') return [(transformer as MultilineElementTransformer).regExpStart];
    return [];
  });
}

function isEmptyTextNode(node: LexicalNode): boolean {
  return $isTextNode(node) && node.getTextContent() === '';
}

/** True when the export of `node` begins a line of raw markdown. Must run in a read. */
function $startsRawLine(node: TextNode): boolean {
  const parent = node.getParent();
  if (parent === null || parent.isInline() || $isQuoteNode(parent)) return false;
  let previous = node.getPreviousSibling();
  while (previous !== null && isEmptyTextNode(previous)) previous = previous.getPreviousSibling();
  if (previous !== null) return $isLineBreakNode(previous);
  return $isParagraphNode(parent) && $isRootNode(parent.getParent());
}

/** The text of the line starting with `node`, up to the next line break. */
function $lineTextFrom(node: TextNode): string {
  let lineText = node.getTextContent();
  for (let sibling = node.getNextSibling(); sibling !== null && !$isLineBreakNode(sibling); sibling = sibling.getNextSibling()) {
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

/** The escapes for a plain (unformatted) text node. Must run in a read. */
export function $markupShapeEscapes(node: TextNode, startPatterns: readonly RegExp[]): MarkupShapeEscapes {
  const text = node.getTextContent();
  const escapedIndexes = new Set<number>();
  let hasUnescapableLineStartMarker = false;
  if ($startsRawLine(node)) {
    const lineText = $lineTextFrom(node);
    if (startPatterns.some((pattern) => pattern.test(lineText))) {
      const escapeIndex = markerEscapeIndex(text);
      if (escapeIndex === -1) hasUnescapableLineStartMarker = true;
      else escapedIndexes.add(escapeIndex);
    }
  }
  const previousText = node.getPreviousSibling()?.getTextContent() ?? '';
  for (let index = text.indexOf('('); index !== -1; index = text.indexOf('(', index + 1)) {
    const precedingCharacter = index > 0 ? text[index - 1] : previousText[previousText.length - 1];
    if (precedingCharacter === ']') escapedIndexes.add(index);
  }
  return {
    escapedIndexes,
    hasMarkupShape: escapedIndexes.size > 0 || hasUnescapableLineStartMarker,
  };
}
