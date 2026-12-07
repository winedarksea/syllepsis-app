// Unedited blocks keep their source bytes on export. Several sources import to the same editor
// content (`\[1\]` and `[1]`, `C:\\share` and `C:\share`, `1.` list numbers, legacy `snake\_case`
// escapes), and export can only write one of them. So import remembers, on each top-level block,
// its source text and its structural signature (noteBlockStructure); export writes the source
// again while the block still has that signature, i.e. while it holds the same content. An edited
// block gets the canonical export (noteMarkdownEscaping), which re-imports to the same content but
// may spell escapes differently. Keying on the signature rather than on an export string matters:
// different content can export to the same text once escapes are chosen (a link `[a](b)` and the
// text `[a](b)`).
//
// Source lines are assigned to blocks in order. A block's line count is that of its export, which
// matches its source except for fenced blocks: Lexical's code import drops a leading blank line and
// trailing blank lines of the code, and an unclosed fence runs to the end of the note. Those are
// measured in the source with the fence rules instead (markdownFences). If a block that should be a
// fence does not start at a fence line, the mapping is lost and later blocks remember nothing.
//
// Import does no round trips. The first export that writes a source checks that it imports to its
// block's structure, alone and with a block after it, so a misassignment can never write another
// block's text and a source that only works at the end of the note (an unclosed fence, which would
// swallow a block added after it) is not reused. The oracle caches these checks.

import { $isCodeNode } from '@lexical/code-core';
import { $getState, $setState, createState } from 'lexical';
import type { LexicalNode } from 'lexical';
import { fencedBlockSourceLineCount } from './markdownFences';
import { $isPluginBlockNode } from './nodes/PluginBlockNode';

interface RememberedBlockSource {
  sourceMarkdown: string;
  blockStructureAtImport: string;
}

function isRememberedBlockSource(value: unknown): value is RememberedBlockSource {
  return typeof value === 'object' && value !== null
    && typeof (value as RememberedBlockSource).sourceMarkdown === 'string'
    && typeof (value as RememberedBlockSource).blockStructureAtImport === 'string';
}

/** Kept in the editor state so it survives undo; pasted copies drop it. */
const rememberedBlockSourceState = createState('noteBlockSource', {
  parse: (value): RememberedBlockSource | null => (isRememberedBlockSource(value) ? value : null),
  resetOnCopyNode: true,
});

/** A paragraph standing in for a block the user adds after this one. */
const FOLLOWING_BLOCK_PROBE = 'following block probe';
const PARAGRAPH_BREAK = '\n\n';
/** Characters that let a block's canonical export differ from a source equal to Lexical's own
 *  export: escapes, character references, special characters, link-shaped and table text. */
const CHARACTERS_CANONICAL_EXPORT_MAY_RESPELL = /[\\&*_`~[\]|(]/;

/** One top-level block of a whole-note export, in document order. */
export interface ExportedTopLevelBlock {
  block: LexicalNode;
  /** Written before the block (paragraph spacing); not part of its source. */
  separator: string;
  /** Lexical's own export of the block, which has as many lines as its canonical export. */
  lexicalMarkdown: string;
}

function isFencedBlock(block: LexicalNode): boolean {
  return $isCodeNode(block) || $isPluginBlockNode(block);
}

/**
 * Must run inside `editor.update`, right after import. `exportedBlocks` is the export of every
 * top-level block; Lexical joins top-level blocks with one newline. `structureOf` gives a block's
 * structural signature.
 */
export function $rememberSourcesOfImportedBlocks(
  sourceMarkdown: string,
  exportedBlocks: ExportedTopLevelBlock[],
  structureOf: (block: LexicalNode) => string,
): void {
  const sourceLines = sourceMarkdown.split('\n');
  let lineIndex = 0;
  for (const { block, separator, lexicalMarkdown } of exportedBlocks) {
    lineIndex += separator.split('\n').length - 1;
    const blockLineCount = isFencedBlock(block)
      ? fencedBlockSourceLineCount(sourceLines, lineIndex)
      : lexicalMarkdown.split('\n').length;
    if (blockLineCount === null || lineIndex + blockLineCount > sourceLines.length) return;
    const sourceOfBlock = sourceLines.slice(lineIndex, lineIndex + blockLineCount).join('\n');
    lineIndex += blockLineCount;
    // The canonical export writes such a source unchanged, so remembering it buys nothing.
    if (sourceOfBlock === lexicalMarkdown && !CHARACTERS_CANONICAL_EXPORT_MAY_RESPELL.test(sourceOfBlock)) continue;
    $setState(block, rememberedBlockSourceState, { sourceMarkdown: sourceOfBlock, blockStructureAtImport: structureOf(block) });
  }
}

/**
 * The block's source, when the block still has the structure it had right after import and the
 * source is safe to write in its place. `currentStructure` computes the block's signature;
 * `importedBlockStructures` is the round-trip oracle. Must run in a read/update.
 */
export function $rememberedSourceOfUneditedBlock(
  block: LexicalNode,
  currentStructure: () => string,
  importedBlockStructures: (candidate: string) => readonly string[],
): string | null {
  const remembered = $getState(block, rememberedBlockSourceState);
  if (remembered === null || currentStructure() !== remembered.blockStructureAtImport) return null;
  const { sourceMarkdown, blockStructureAtImport } = remembered;
  const expectedWithProbe = [blockStructureAtImport, ...importedBlockStructures(FOLLOWING_BLOCK_PROBE)];
  const sameBlocks = (actual: readonly string[], expected: readonly string[]) =>
    actual.length === expected.length && actual.every((structure, index) => structure === expected[index]);
  const sourceIsSafeToReuse = sameBlocks(importedBlockStructures(sourceMarkdown), [blockStructureAtImport])
    && sameBlocks(importedBlockStructures(sourceMarkdown + PARAGRAPH_BREAK + FOLLOWING_BLOCK_PROBE), expectedWithProbe);
  return sourceIsSafeToReuse ? sourceMarkdown : null;
}
