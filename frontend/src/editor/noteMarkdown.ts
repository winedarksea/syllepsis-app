// Markdown <-> Lexical conversion for note bodies. Edit mode saves whatever the export produces,
// so export must re-import to the same editor content, and an unedited block should come back as
// the bytes it was read from: blank lines are imported line by line (`shouldPreserveNewLines`)
// and then mapped to paragraphs by noteParagraphSpacing, text is escaped so it re-imports exactly
// but no more than needed (noteMarkdownEscaping), unedited blocks are written as their remembered
// source (noteBlockSourceMemo), and pipe tables are carried verbatim by PipeTableNode.

import { $convertFromMarkdownString, $convertToMarkdownString, LINK, TRANSFORMERS } from '@lexical/markdown';
import type { ElementTransformer, MultilineElementTransformer, Transformer } from '@lexical/markdown';
import { $getRoot, $isDecoratorNode, $isElementNode } from 'lexical';
import type { ElementNode, LexicalNode } from 'lexical';
import { $createPipeTableNode, $isPipeTableNode, PipeTableNode } from './nodes/PipeTableNode';
import { createPluginCodeTransformer } from './pluginCodeTransformer';
import {
  createPlainTextExportTransformer,
  exportBlockWithLexicalEscaping,
  exportBlockWithMinimalEscaping,
} from './noteMarkdownEscaping';
import { $rememberedSourceOfUneditedBlock, $rememberSourcesOfImportedBlocks } from './noteBlockSourceMemo';
import type { ExportedTopLevelBlock } from './noteBlockSourceMemo';
import { $blockStructureSignature } from './noteBlockStructure';
import { markdownFormatMaskFor, roundTrip } from './noteRoundTripOracle';
import { $normalizeParagraphSpacingAfterImport, blockSeparatorPrefix } from './noteParagraphSpacing';
import { PIPE_TABLE_ROW, PIPE_TABLE_SEPARATOR } from './pipeTableSyntax';
import { NOTE_LINK_TRANSFORMER } from './noteLinkMarkdownTransformer';

const PRESERVE_BLANK_LINES = true;

/** GFM tables need a header row followed by a `|---|` separator; following rows continue until
 *  the first line that is not a pipe row. */
export const PIPE_TABLE_TRANSFORMER: MultilineElementTransformer = {
  type: 'multiline-element',
  dependencies: [PipeTableNode],
  regExpStart: PIPE_TABLE_ROW,
  handleImportAfterStartMatch: ({ lines, rootNode, startLineIndex }) => {
    const separatorLine = lines[startLineIndex + 1];
    if (separatorLine === undefined || !PIPE_TABLE_SEPARATOR.test(separatorLine)) return null;
    let lastTableLineIndex = startLineIndex + 1;
    while (lastTableLineIndex + 1 < lines.length && PIPE_TABLE_ROW.test(lines[lastTableLineIndex + 1])) {
      lastTableLineIndex++;
    }
    rootNode.append($createPipeTableNode(lines.slice(startLineIndex, lastTableLineIndex + 1).join('\n')));
    return [true, lastTableLineIndex];
  },
  export: (node) => ($isPipeTableNode(node) ? node.getMarkdown() : null),
  // Import is fully handled above; typing `|` in the editor never builds a table node.
  replace: () => false,
};

/** Lexical's transformers with its LINK replaced by one whose link text round-trips. */
const NOTE_BUILT_IN_TRANSFORMERS: Transformer[] = TRANSFORMERS.map((transformer) =>
  (transformer === LINK ? NOTE_LINK_TRANSFORMER : transformer));

/** Transformers for a note body. Plugin-claimed code fences come before the built-in CODE one. */
export function noteMarkdownTransformers(pluginRenderLanguages: string[]): Transformer[] {
  const pluginTransformer = createPluginCodeTransformer(pluginRenderLanguages);
  return pluginTransformer
    ? [PIPE_TABLE_TRANSFORMER, pluginTransformer, ...NOTE_BUILT_IN_TRANSFORMERS]
    : [PIPE_TABLE_TRANSFORMER, ...NOTE_BUILT_IN_TRANSFORMERS];
}

/** Must run inside `editor.update`. */
export function $importNoteMarkdown(markdown: string, transformers: Transformer[]) {
  $convertFromMarkdownString(markdown, transformers, undefined, PRESERVE_BLANK_LINES);
  $normalizeParagraphSpacingAfterImport($getRoot());
  const formatMask = markdownFormatMaskFor(transformers);
  $rememberSourcesOfImportedBlocks(
    markdown,
    $exportTopLevelBlocksForLineMapping(transformers),
    (block) => $blockStructureSignature(block, formatMask),
  );
}

/** Lexical's block export for one top-level node: the first block transformer that claims it,
 *  else its children (elements) or text content (decorators), as `$convertToMarkdownString` does. */
function exportTopLevelBlock(
  block: LexicalNode,
  blockTransformers: Array<ElementTransformer | MultilineElementTransformer>,
  exportChildren: (node: ElementNode) => string,
): string {
  for (const transformer of blockTransformers) {
    const blockMarkdown = transformer.export?.(block, exportChildren);
    if (blockMarkdown != null) return blockMarkdown;
  }
  if ($isElementNode(block)) return exportChildren(block);
  if ($isDecoratorNode(block)) return block.getTextContent();
  return '';
}

const exportTransformersByNoteTransformers = new WeakMap<Transformer[], Transformer[]>();
/** Non-null during `$exportTopLevelBlocksForLineMapping`: blocks are collected there with Lexical's
 *  own (cheap) export, which has the lines of the canonical one. */
let activeLineMappingBlockCollector: ExportedTopLevelBlock[] | null = null;

/** The note transformers rearranged for export: one element transformer claims every top-level
 *  block, so it can add the paragraph separator and choose escapes per block, and a plain-text
 *  transformer replaces Lexical's escaping of unformatted text. */
function exportTransformersFor(transformers: Transformer[]): Transformer[] {
  const cached = exportTransformersByNoteTransformers.get(transformers);
  if (cached) return cached;
  const formatMask = markdownFormatMaskFor(transformers);
  // Same precedence as Lexical's export: multiline element transformers before element ones.
  const blockTransformers = [
    ...transformers.filter((transformer): transformer is MultilineElementTransformer => transformer.type === 'multiline-element'),
    ...transformers.filter((transformer): transformer is ElementTransformer => transformer.type === 'element'),
  ];
  const topLevelBlockTransformer: ElementTransformer = {
    type: 'element',
    dependencies: [],
    regExp: /(?!)/,
    replace: () => false,
    export: (block, exportChildren) => {
      const separator = blockSeparatorPrefix(block);
      const exportBlock = () => exportTopLevelBlock(block, blockTransformers, exportChildren);
      if (activeLineMappingBlockCollector !== null) {
        const lexicalMarkdown = exportBlockWithLexicalEscaping(exportBlock);
        activeLineMappingBlockCollector.push({ block, separator, lexicalMarkdown });
        return separator + lexicalMarkdown;
      }
      const rememberedSource = $rememberedSourceOfUneditedBlock(
        block,
        () => $blockStructureSignature(block, formatMask),
        (candidate) => roundTrip(candidate, transformers).blockStructures,
      );
      return separator + (rememberedSource ?? exportBlockWithMinimalEscaping(block, exportBlock, transformers));
    },
  };
  const exportTransformers: Transformer[] = [
    topLevelBlockTransformer,
    ...transformers.filter((transformer) => transformer.type === 'text-format' || transformer.type === 'text-match'),
    createPlainTextExportTransformer(transformers),
  ];
  exportTransformersByNoteTransformers.set(transformers, exportTransformers);
  return exportTransformers;
}

/** Lexical's export of every top-level block, in order. Must run in a read/update. */
function $exportTopLevelBlocksForLineMapping(transformers: Transformer[]): ExportedTopLevelBlock[] {
  const collectedBlocks: ExportedTopLevelBlock[] = [];
  activeLineMappingBlockCollector = collectedBlocks;
  try {
    $convertToMarkdownString(exportTransformersFor(transformers), undefined, PRESERVE_BLANK_LINES);
  } finally {
    activeLineMappingBlockCollector = null;
  }
  return collectedBlocks;
}

/** Must run inside an editor read or update. */
export function $exportNoteMarkdown(transformers: Transformer[]): string {
  return $convertToMarkdownString(exportTransformersFor(transformers), undefined, PRESERVE_BLANK_LINES);
}
