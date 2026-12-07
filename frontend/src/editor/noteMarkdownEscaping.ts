// Escaping of text on markdown export. Lexical's preserve-mode export backslash-escapes every
// `*`, `_`, `` ` `` and `~` in unformatted text, so saving an edited note rewrote `snake_case` as
// `snake\_case` and `2 * 3` as `2 \* 3`. Here such a character is escaped only when leaving it
// bare would re-import as markup. Round trips are the oracle: a candidate block is accepted when
// importing it and exporting with Lexical's full escaping gives the same text as exporting the
// original block with full escaping (that text pins down the block's structure and text). The
// search works per block and per character (all `*` of a block escaped or none), so a literal
// `\*word\*` keeps both escapes rather than an odd-looking minimal `*word\*`.
//
// Every candidate also protects backslashes and `&#NN;` against import unescaping
// (noteTextProtection), at a per-node level found by round trips when the default is not enough.

import { $convertFromMarkdownString, $convertToMarkdownString } from '@lexical/markdown';
import type { TextFormatTransformer, TextMatchTransformer, Transformer } from '@lexical/markdown';
import { $getRoot, $isElementNode, $isTextNode, createEditor } from 'lexical';
import type { Klass, LexicalEditor, LexicalNode, NodeKey, TextFormatType, TextNode } from 'lexical';
import { isFollowedByLineEnd, protectTextForImport, textNeedsProtection } from './noteTextProtection';

export const NOTE_MARKDOWN_ESCAPING_CONFIG = {
  /** Round-trip results cached per transformer set; cleared wholesale when full. */
  maximumCachedRoundTrips: 2000,
  /** Highest number of unescape passes a text node is protected against. */
  maximumProtectionLevel: 4,
  /** Round trips spent per block adjusting protection levels before settling for the defaults. */
  maximumProtectionLevelSearchRoundTrips: 24,
} as const;

const PRESERVE_BLANK_LINES = true;
/** The characters Lexical's preserve-mode export escapes in plain text. */
const MARKDOWN_SPECIAL_CHARACTERS: readonly string[] = ['*', '_', '`', '~'];

type ProtectionLevels = ReadonlyMap<NodeKey, number>;

/** Inline code is not unescaped (except at the start of a line); other text once. */
function defaultProtectionLevel(node: TextNode): number {
  return node.hasFormat('code') ? 0 : 1;
}

/** Which special characters the plain-text exporter escapes during one export pass, which it met,
 *  and the protection levels that differ from the default. `null` means the exporter stands aside
 *  and Lexical's own export applies. */
interface PlainTextEscapePass {
  escapedCharacters: ReadonlySet<string>;
  specialCharactersSeen: Set<string>;
  protectionLevels: ProtectionLevels;
}
let activePlainTextEscapePass: PlainTextEscapePass | null = null;

interface RoundTripResult {
  /** The candidate imported and exported again with Lexical's own escaping. */
  reExported: string;
  /** The texts of the imported text nodes, in document order. */
  importedTexts: string[];
}
interface RoundTripOracle {
  scratchEditor: LexicalEditor;
  resultByCandidate: Map<string, RoundTripResult>;
}
const roundTripOracleByTransformers = new WeakMap<Transformer[], RoundTripOracle>();

/** Text-match transformer that exports text nodes with the escapes and protection chosen by the
 *  active pass. Listed last so real text-match transformers (links) keep priority. */
export function createPlainTextExportTransformer(transformers: Transformer[]): TextMatchTransformer {
  const markdownFormats = new Set<TextFormatType>(
    transformers
      .filter((transformer): transformer is TextFormatTransformer => transformer.type === 'text-format')
      .flatMap((transformer) => transformer.format),
  );
  const hasMarkdownFormat = (node: TextNode) => [...markdownFormats].some((format) => node.hasFormat(format));
  return {
    type: 'text-match',
    dependencies: [],
    regExp: /(?!)/,
    export: (node, _exportChildren, exportFormat) => {
      const pass = activePlainTextEscapePass;
      if (pass === null || !$isTextNode(node)) return null;
      const protectionLevel = pass.protectionLevels.get(node.getKey()) ?? defaultProtectionLevel(node);
      const text = node.getTextContent();
      if (node.hasFormat('code')) {
        return protectionLevel === 0 ? null : exportFormat(node, protectTextForImport(text, protectionLevel, false));
      }
      if (hasMarkdownFormat(node)) {
        // Lexical adds the tags and its full `*_`~` escaping; closing tags may follow the text.
        return exportFormat(node, protectTextForImport(text, protectionLevel, false));
      }
      // Exporting empty text emits only the closing tags still owed by earlier formatted siblings
      // and updates Lexical's open-tag bookkeeping exactly as exporting this node would.
      const closingTagsOwedByPreviousSiblings = exportFormat(node, '');
      return closingTagsOwedByPreviousSiblings + protectTextForImport(
        text,
        protectionLevel,
        isFollowedByLineEnd(node),
        (character) => {
          if (!MARKDOWN_SPECIAL_CHARACTERS.includes(character)) return false;
          pass.specialCharactersSeen.add(character);
          return pass.escapedCharacters.has(character);
        },
      );
    },
  };
}

function runExportPass(exportBlock: () => string, pass: PlainTextEscapePass | null): string {
  activePlainTextEscapePass = pass;
  try {
    return exportBlock();
  } finally {
    activePlainTextEscapePass = null;
  }
}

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
      resultByCandidate: new Map(),
    };
    roundTripOracleByTransformers.set(transformers, oracle);
  }
  return oracle;
}

function roundTrip(candidate: string, transformers: Transformer[]): RoundTripResult {
  const oracle = roundTripOracleFor(transformers);
  const cachedResult = oracle.resultByCandidate.get(candidate);
  if (cachedResult !== undefined) return cachedResult;
  const result: RoundTripResult = { reExported: '', importedTexts: [] };
  // A separate editor, so the oracle never touches the note being exported. Lexical saves and
  // restores its active-editor state around this nested update.
  oracle.scratchEditor.update(() => {
    $convertFromMarkdownString(candidate, transformers, undefined, PRESERVE_BLANK_LINES);
    result.reExported = $convertToMarkdownString(transformers, undefined, PRESERVE_BLANK_LINES);
  }, { discrete: true });
  // Read after the update so Lexical's normalisation has merged adjacent text nodes, as it has in
  // the note being exported.
  oracle.scratchEditor.getEditorState().read(() => {
    result.importedTexts = $getRoot().getAllTextNodes().map((textNode) => textNode.getTextContent());
  });
  if (oracle.resultByCandidate.size >= NOTE_MARKDOWN_ESCAPING_CONFIG.maximumCachedRoundTrips) {
    oracle.resultByCandidate.clear();
  }
  oracle.resultByCandidate.set(candidate, result);
  return result;
}

/** True when `candidate` re-imports to a block whose fully escaped export is `reference`. */
function candidateRoundTripsToReference(candidate: string, reference: string, transformers: Transformer[]): boolean {
  return roundTrip(candidate, transformers).reExported === reference;
}

/**
 * Protection levels under which `exportWithLevels` round-trips, or null. Starts from the defaults
 * and, while the re-imported text nodes line up with the block's, raises the level of the first
 * node that came back shorter (unescaped more often than protected) or lowers it when longer.
 */
function searchProtectionLevels(
  blockTextNodes: TextNode[],
  exportWithLevels: (levels: ProtectionLevels) => string,
  structureReference: string,
  transformers: Transformer[],
): ProtectionLevels | null {
  const levels = new Map<NodeKey, number>();
  for (let attempt = 0; attempt < NOTE_MARKDOWN_ESCAPING_CONFIG.maximumProtectionLevelSearchRoundTrips; attempt++) {
    const { reExported, importedTexts } = roundTrip(exportWithLevels(levels), transformers);
    if (reExported === structureReference) return levels;
    if (importedTexts.length !== blockTextNodes.length) return null;
    const mismatchIndex = blockTextNodes.findIndex((node, index) => node.getTextContent() !== importedTexts[index]);
    if (mismatchIndex === -1) return null;
    const mismatchedNode = blockTextNodes[mismatchIndex];
    const currentLevel = levels.get(mismatchedNode.getKey()) ?? defaultProtectionLevel(mismatchedNode);
    const nextLevel = importedTexts[mismatchIndex].length < mismatchedNode.getTextContent().length
      ? currentLevel + 1
      : currentLevel - 1;
    if (nextLevel < 0 || nextLevel > NOTE_MARKDOWN_ESCAPING_CONFIG.maximumProtectionLevel) return null;
    levels.set(mismatchedNode.getKey(), nextLevel);
  }
  return null;
}

/** A block's export, and Lexical's own fully escaped export of it, which pins down its structure
 *  for round-trip checks (`candidateRoundTripsToBlockStructure`). */
export interface MinimallyEscapedBlockExport {
  markdown: string;
  structureReference: string;
}

/**
 * Export one top-level block so it re-imports exactly, with as few escapes as round trips allow.
 * `exportBlock` runs the block through the export transformers; it is called several times with
 * different escape passes. `transformers` are the plain note transformers, used by the oracle for
 * import and reference. Must run in a read/update.
 */
export function exportBlockWithMinimalEscaping(
  block: LexicalNode,
  exportBlock: () => string,
  transformers: Transformer[],
): MinimallyEscapedBlockExport {
  const structureReference = runExportPass(exportBlock, null);
  const accept = (markdown: string): MinimallyEscapedBlockExport => ({ markdown, structureReference });
  const exportWith = (escapedCharacters: ReadonlySet<string>, protectionLevels: ProtectionLevels) =>
    runExportPass(exportBlock, { escapedCharacters, specialCharactersSeen: new Set(), protectionLevels });

  const blockTextNodes = $isElementNode(block) ? block.getAllTextNodes() : [];
  const unescapedPass: PlainTextEscapePass = { escapedCharacters: new Set(), specialCharactersSeen: new Set(), protectionLevels: new Map() };
  const unescapedCandidate = runExportPass(exportBlock, unescapedPass);
  const needsProtection = blockTextNodes.some((node) => textNeedsProtection(node.getTextContent()));
  if (unescapedPass.specialCharactersSeen.size === 0 && !needsProtection) return accept(unescapedCandidate);
  if (candidateRoundTripsToReference(unescapedCandidate, structureReference, transformers)) return accept(unescapedCandidate);

  // Fix the protection levels with every special character escaped (the escaping most likely to
  // keep the structure), then drop each character's escapes the oracle shows are unnecessary.
  // When no levels round-trip, full escaping at the default levels is kept: it is Lexical's own
  // escaping plus protection, the most faithful text available.
  const allSpecialCharacters = new Set(unescapedPass.specialCharactersSeen);
  const protectionLevels = searchProtectionLevels(
    blockTextNodes,
    (levels) => exportWith(allSpecialCharacters, levels),
    structureReference,
    transformers,
  );
  if (protectionLevels === null) return accept(exportWith(allSpecialCharacters, new Map()));
  const escapedCharacters = new Set(allSpecialCharacters);
  let acceptedCandidate = exportWith(escapedCharacters, protectionLevels);
  for (const character of allSpecialCharacters) {
    escapedCharacters.delete(character);
    const candidate = exportWith(escapedCharacters, protectionLevels);
    if (candidateRoundTripsToReference(candidate, structureReference, transformers)) {
      acceptedCandidate = candidate;
    } else {
      escapedCharacters.add(character);
    }
  }
  return accept(acceptedCandidate);
}

/** True when `candidate` (a block's markdown) imports to a block with the given structure
 *  reference, as `exportBlockWithMinimalEscaping` returned it. */
export function candidateRoundTripsToBlockStructure(
  candidate: string,
  structureReference: string,
  transformers: Transformer[],
): boolean {
  return candidateRoundTripsToReference(candidate, structureReference, transformers);
}
