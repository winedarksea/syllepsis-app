// Unedited blocks keep their source bytes on export. Several sources import to the same editor
// content (`\[1\]` and `[1]`, `C:\\share` and `C:\share`, `1.` list numbers, legacy `snake\_case`
// escapes), and export can only write one of them. So import remembers, on each top-level block,
// its source text and the export it had right after import; export writes the source again while
// the block still exports to that same text, i.e. while it is unedited. An edited block gets the
// canonical export (noteMarkdownEscaping), which re-imports to the same content but may spell
// escapes differently.
//
// Source lines are assigned to blocks by position, which needs the canonical export of the whole
// note to have as many lines as the source (true unless import itself changed the line count,
// e.g. an unclosed fence followed by blank lines at the end of the note). Without that, no block
// remembers its source. Each remembered source is also checked to import to its block's
// structure, alone and with a block after it, so a misassignment can never write another block's
// text and a source that only works at the end of the note (an unclosed fence, which would swallow
// a block added after it) is not reused.

import { $getState, $setState, createState } from 'lexical';
import type { LexicalNode } from 'lexical';

interface RememberedBlockSource {
  sourceMarkdown: string;
  canonicalMarkdownAtImport: string;
}

function isRememberedBlockSource(value: unknown): value is RememberedBlockSource {
  return typeof value === 'object' && value !== null
    && typeof (value as RememberedBlockSource).sourceMarkdown === 'string'
    && typeof (value as RememberedBlockSource).canonicalMarkdownAtImport === 'string';
}

/** Kept in the editor state so it survives undo; pasted copies drop it. */
const rememberedBlockSourceState = createState('noteBlockSource', {
  parse: (value): RememberedBlockSource | null => (isRememberedBlockSource(value) ? value : null),
  resetOnCopyNode: true,
});

/** A paragraph after a blank line, standing in for a block the user adds after this one. */
const FOLLOWING_BLOCK_PROBE = '\n\nfollowing block probe';

/** One top-level block of a canonical whole-note export, in document order. */
export interface CanonicalTopLevelBlockExport {
  block: LexicalNode;
  /** Written before the block (paragraph spacing); not part of its remembered source. */
  separator: string;
  markdown: string;
  structureReference: string;
}

/**
 * Must run inside `editor.update`, right after import. `canonicalBlocks` is the canonical export
 * of every top-level block; Lexical joins top-level blocks with one newline.
 * `sourceImportsToBlockStructure` is the round-trip check for a candidate source.
 */
export function $rememberSourcesOfImportedBlocks(
  sourceMarkdown: string,
  canonicalBlocks: CanonicalTopLevelBlockExport[],
  sourceImportsToBlockStructure: (candidateSource: string, structureReference: string) => boolean,
): void {
  const sourceLines = sourceMarkdown.split('\n');
  const canonicalNote = canonicalBlocks.map(({ separator, markdown }) => separator + markdown).join('\n');
  if (canonicalNote === sourceMarkdown || canonicalNote.split('\n').length !== sourceLines.length) return;
  let lineIndex = 0;
  for (const { block, separator, markdown, structureReference } of canonicalBlocks) {
    lineIndex += separator.split('\n').length - 1;
    const blockLineCount = markdown.split('\n').length;
    const sourceOfBlock = sourceLines.slice(lineIndex, lineIndex + blockLineCount).join('\n');
    lineIndex += blockLineCount;
    if (sourceOfBlock === markdown) continue;
    const sourceIsSafeToReuse = sourceImportsToBlockStructure(sourceOfBlock, structureReference)
      && sourceImportsToBlockStructure(sourceOfBlock + FOLLOWING_BLOCK_PROBE, structureReference + FOLLOWING_BLOCK_PROBE);
    if (!sourceIsSafeToReuse) continue;
    $setState(block, rememberedBlockSourceState, { sourceMarkdown: sourceOfBlock, canonicalMarkdownAtImport: markdown });
  }
}

/** The block's source, when it still exports to what it did right after import. Must run in a
 *  read/update. */
export function rememberedSourceOfUneditedBlock(block: LexicalNode, canonicalMarkdown: string): string | null {
  const remembered = $getState(block, rememberedBlockSourceState);
  return remembered !== null && remembered.canonicalMarkdownAtImport === canonicalMarkdown
    ? remembered.sourceMarkdown
    : null;
}
