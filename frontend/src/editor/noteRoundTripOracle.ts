// The round-trip oracle: imports a candidate markdown text in a scratch editor, the way a note is
// imported (preserve-mode import, then paragraph spacing), and reports the structural signature of
// each top-level block it produced (noteBlockStructure). Escape choices and source reuse are
// accepted only when the candidate imports to exactly the expected blocks.

import { $convertFromMarkdownString } from '@lexical/markdown';
import type { Transformer } from '@lexical/markdown';
import { $getRoot, createEditor } from 'lexical';
import type { Klass, LexicalEditor, LexicalNode } from 'lexical';
import { $blockStructureSignature, markdownFormatMask } from './noteBlockStructure';
import { NOTE_MARKDOWN_ESCAPING_CONFIG } from './noteMarkdownEscapingConfig';
import { $normalizeParagraphSpacingAfterImport } from './noteParagraphSpacing';

const PRESERVE_BLANK_LINES = true;

export interface RoundTripResult {
  /** Signature of each top-level block the candidate imports to, in order. */
  blockStructures: readonly string[];
  /** The texts of the imported text nodes, in document order. */
  importedTexts: readonly string[];
}

interface RoundTripOracle {
  scratchEditor: LexicalEditor;
  formatMask: number;
  resultByCandidate: Map<string, RoundTripResult>;
  cachedCharacters: number;
}
const roundTripOracleByTransformers = new WeakMap<Transformer[], RoundTripOracle>();

function roundTripOracleFor(transformers: Transformer[]): RoundTripOracle {
  let oracle = roundTripOracleByTransformers.get(transformers);
  if (!oracle) {
    const nodeClasses = new Set<Klass<LexicalNode>>(
      transformers.flatMap((transformer) => (transformer.type === 'text-format' ? [] : transformer.dependencies)),
    );
    oracle = {
      scratchEditor: createEditor({
        nodes: [...nodeClasses],
        onError: (error) => { throw error; },
      }),
      formatMask: markdownFormatMask(transformers),
      resultByCandidate: new Map(),
      cachedCharacters: 0,
    };
    roundTripOracleByTransformers.set(transformers, oracle);
  }
  return oracle;
}

/** The markdown-expressible text format bits of a transformer set (cached). */
export function markdownFormatMaskFor(transformers: Transformer[]): number {
  return roundTripOracleFor(transformers).formatMask;
}

function resultSize(candidate: string, result: RoundTripResult): number {
  let size = candidate.length;
  for (const structure of result.blockStructures) size += structure.length;
  for (const text of result.importedTexts) size += text.length;
  return size;
}

export function roundTrip(candidate: string, transformers: Transformer[]): RoundTripResult {
  const oracle = roundTripOracleFor(transformers);
  const cachedResult = oracle.resultByCandidate.get(candidate);
  if (cachedResult !== undefined) return cachedResult;
  // A separate editor, so the oracle never touches the note being exported. Lexical saves and
  // restores its active-editor state around this nested update.
  oracle.scratchEditor.update(() => {
    $convertFromMarkdownString(candidate, transformers, undefined, PRESERVE_BLANK_LINES);
    $normalizeParagraphSpacingAfterImport($getRoot());
  }, { discrete: true });
  // Read after the update so Lexical's normalisation has merged adjacent text nodes, as it has in
  // the note being exported.
  const result = oracle.scratchEditor.getEditorState().read((): RoundTripResult => ({
    blockStructures: $getRoot().getChildren().map((block) => $blockStructureSignature(block, oracle.formatMask)),
    importedTexts: $getRoot().getAllTextNodes().map((textNode) => textNode.getTextContent()),
  }));
  const size = resultSize(candidate, result);
  if (oracle.cachedCharacters + size > NOTE_MARKDOWN_ESCAPING_CONFIG.maximumCachedRoundTripCharacters) {
    oracle.resultByCandidate.clear();
    oracle.cachedCharacters = 0;
  }
  oracle.resultByCandidate.set(candidate, result);
  oracle.cachedCharacters += size;
  return result;
}

/** True when `candidate` imports to exactly the blocks with the given signatures. */
export function candidateImportsAsBlocks(
  candidate: string,
  expectedBlockStructures: readonly string[],
  transformers: Transformer[],
): boolean {
  const { blockStructures } = roundTrip(candidate, transformers);
  return blockStructures.length === expectedBlockStructures.length
    && blockStructures.every((structure, index) => structure === expectedBlockStructures[index]);
}
