// Structural signature of a top-level block: what markdown can express about it (node types, text,
// markdown formats, link URLs, heading tags, list types, code language). Round-trip checks compare
// signatures rather than export strings, because one export string can come from different
// editor content (a paragraph `# x` and a heading `x` both export `# x` once the escape is lost),
// and the source memo uses the signature to tell an unedited block from an edited one.
//
// Ignored on purpose: alignment, indent, direction, text style, non-markdown formats (underline),
// list item values (derived from the list start) and node state. Adjacent text runs with the same
// markdown format are merged and empty ones dropped, so the signature is the same before and after
// Lexical's text node normalisation. Inline decorators (category chips, clozes) count as their text,
// which is what markdown stores for them.

import { $isCodeNode } from '@lexical/code-core';
import { $isDecoratorNode, $isElementNode, $isLineBreakNode, $isTextNode, TEXT_TYPE_TO_FORMAT } from 'lexical';
import type { ElementNode, LexicalNode } from 'lexical';
import type { TextFormatTransformer, Transformer } from '@lexical/markdown';

const MARKDOWN_EXPRESSIBLE_ELEMENT_FIELDS = ['tag', 'listType', 'start', 'checked', 'url', 'title'] as const;
/** Serialized fields of block decorators that markdown does not carry. */
const IGNORED_DECORATOR_FIELDS = new Set(['version', '$', 'format', 'type']);

type BlockStructure =
  | { text: string; format: number }
  | { lineBreak: true }
  | { type: string; fields: Record<string, unknown>; children?: BlockStructure[] };

/** The text format bits the transformers can write as markdown. */
export function markdownFormatMask(transformers: Transformer[]): number {
  return transformers
    .filter((transformer): transformer is TextFormatTransformer => transformer.type === 'text-format')
    .flatMap((transformer) => transformer.format)
    .reduce((mask, format) => mask | TEXT_TYPE_TO_FORMAT[format], 0);
}

function describeChildren(element: ElementNode, formatMask: number): BlockStructure[] {
  const children: BlockStructure[] = [];
  for (const child of element.getChildren()) {
    if ($isTextNode(child) || ($isDecoratorNode(child) && child.isInline())) {
      const text = child.getTextContent();
      if (text === '') continue;
      const format = $isTextNode(child) ? child.getFormat() & formatMask : 0;
      const previous = children[children.length - 1];
      if (previous !== undefined && 'text' in previous && previous.format === format) previous.text += text;
      else children.push({ text, format });
    } else {
      children.push(describeNode(child, formatMask));
    }
  }
  return children;
}

function describeNode(node: LexicalNode, formatMask: number): BlockStructure {
  if ($isLineBreakNode(node)) return { lineBreak: true };
  // Code is compared as text: the live editor splits it into highlight nodes, an import does not.
  if ($isCodeNode(node)) return { type: 'code', fields: { language: node.getLanguage() ?? null, text: node.getTextContent() } };
  if ($isTextNode(node)) return { text: node.getTextContent(), format: node.getFormat() & formatMask };
  const serialized = node.exportJSON() as unknown as Record<string, unknown>;
  const fields: Record<string, unknown> = {};
  if ($isElementNode(node)) {
    for (const field of MARKDOWN_EXPRESSIBLE_ELEMENT_FIELDS) {
      if (serialized[field] !== undefined) fields[field] = serialized[field];
    }
    return { type: node.getType(), fields, children: describeChildren(node, formatMask) };
  }
  for (const [field, value] of Object.entries(serialized)) {
    if (!IGNORED_DECORATOR_FIELDS.has(field)) fields[field] = value;
  }
  return { type: node.getType(), fields };
}

/** The block's structural signature. Must run in a read/update. */
export function $blockStructureSignature(block: LexicalNode, formatMask: number): string {
  return JSON.stringify(describeNode(block, formatMask));
}
