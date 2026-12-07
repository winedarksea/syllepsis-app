// Escaping of text on markdown export. Lexical's preserve-mode export backslash-escapes every
// `*`, `_`, `` ` `` and `~` in unformatted text, so saving an edited note rewrote `snake_case` as
// `snake\_case` and `2 * 3` as `2 \* 3`. Here such a character is escaped only when leaving it
// bare would re-import as markup. Round trips are the oracle (noteRoundTripOracle): a candidate
// block is accepted when it imports to a block with the same structural signature as the original
// (node types, text, formats, link URLs), so a heading-for-paragraph swap is seen even though
// both export alike. The search works per block and per character (all `*` of a block escaped or
// none), so a literal `\*word\*` keeps both escapes rather than an odd-looking minimal `*word\*`.
//
// Markup shapes that are not one special character (line-start block markers, link-shaped text)
// are always escaped (noteMarkupShapeEscapes). Every candidate also protects backslashes and
// `&#NN;` against import unescaping (noteTextProtection), at a per-node level found by round trips
// when the default is not enough.

import type { TextFormatTransformer, TextMatchTransformer, Transformer } from '@lexical/markdown';
import { $isElementNode, $isTextNode } from 'lexical';
import type { LexicalNode, NodeKey, TextFormatType, TextNode } from 'lexical';
import { $blockStructureSignature } from './noteBlockStructure';
import { NOTE_MARKDOWN_ESCAPING_CONFIG } from './noteMarkdownEscapingConfig';
import { $markupShapeEscapes, blockStartPatterns } from './noteMarkupShapeEscapes';
import { candidateImportsAsBlocks, markdownFormatMaskFor, roundTrip } from './noteRoundTripOracle';
import { isFollowedByLineEnd, protectTextForImport, textNeedsProtection } from './noteTextProtection';

/** The characters Lexical's preserve-mode export escapes in plain text. */
const MARKDOWN_SPECIAL_CHARACTERS: readonly string[] = ['*', '_', '`', '~'];

type ProtectionLevels = ReadonlyMap<NodeKey, number>;

/** Inline code is not unescaped (except at the start of a line); other text once. */
function defaultProtectionLevel(node: TextNode): number {
  return node.hasFormat('code') ? 0 : 1;
}

/** Which special characters the plain-text exporter escapes during one export pass, which it met,
 *  whether it met markup shapes, and the protection levels that differ from the default. `null`
 *  means the exporter stands aside and Lexical's own export applies. */
interface PlainTextEscapePass {
  escapedCharacters: ReadonlySet<string>;
  specialCharactersSeen: Set<string>;
  markupShapeSeen: boolean;
  protectionLevels: ProtectionLevels;
}
let activePlainTextEscapePass: PlainTextEscapePass | null = null;

function newEscapePass(escapedCharacters: ReadonlySet<string>, protectionLevels: ProtectionLevels): PlainTextEscapePass {
  return { escapedCharacters, specialCharactersSeen: new Set(), markupShapeSeen: false, protectionLevels };
}

/** Text-match transformer that exports text nodes with the escapes and protection chosen by the
 *  active pass. Listed last so real text-match transformers (links) keep priority. */
export function createPlainTextExportTransformer(transformers: Transformer[]): TextMatchTransformer {
  const markdownFormats = new Set<TextFormatType>(
    transformers
      .filter((transformer): transformer is TextFormatTransformer => transformer.type === 'text-format')
      .flatMap((transformer) => transformer.format),
  );
  const hasMarkdownFormat = (node: TextNode) => [...markdownFormats].some((format) => node.hasFormat(format));
  const startPatterns = blockStartPatterns(transformers);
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
      const { escapedIndexes, hasMarkupShape } = $markupShapeEscapes(node, startPatterns);
      if (hasMarkupShape) pass.markupShapeSeen = true;
      // Exporting empty text emits only the closing tags still owed by earlier formatted siblings
      // and updates Lexical's open-tag bookkeeping exactly as exporting this node would.
      const closingTagsOwedByPreviousSiblings = exportFormat(node, '');
      return closingTagsOwedByPreviousSiblings + protectTextForImport(
        text,
        protectionLevel,
        isFollowedByLineEnd(node),
        (character, index) => {
          if (MARKDOWN_SPECIAL_CHARACTERS.includes(character)) {
            pass.specialCharactersSeen.add(character);
            if (pass.escapedCharacters.has(character)) return true;
          }
          return escapedIndexes.has(index);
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

/** The block exported by Lexical alone (its own escaping, no protection). It has the same lines
 *  as the canonical export, at a fraction of the cost. */
export function exportBlockWithLexicalEscaping(exportBlock: () => string): string {
  return runExportPass(exportBlock, null);
}

/**
 * Protection levels under which `exportWithLevels` round-trips, or null. Starts from the defaults
 * and, while the re-imported text nodes line up with the block's, raises the level of the first
 * node that came back shorter (unescaped more often than protected) or lowers it when longer.
 */
function searchProtectionLevels(
  blockTextNodes: TextNode[],
  exportWithLevels: (levels: ProtectionLevels) => string,
  blockStructures: readonly string[],
  transformers: Transformer[],
): ProtectionLevels | null {
  const levels = new Map<NodeKey, number>();
  for (let attempt = 0; attempt < NOTE_MARKDOWN_ESCAPING_CONFIG.maximumProtectionLevelSearchRoundTrips; attempt++) {
    const candidate = exportWithLevels(levels);
    if (candidateImportsAsBlocks(candidate, blockStructures, transformers)) return levels;
    const { importedTexts } = roundTrip(candidate, transformers);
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

/**
 * Export one top-level block so it re-imports exactly, with as few escapes as round trips allow.
 * `exportBlock` runs the block through the export transformers; it is called several times with
 * different escape passes. `transformers` are the plain note transformers, used by the oracle.
 * Must run in a read/update.
 */
export function exportBlockWithMinimalEscaping(
  block: LexicalNode,
  exportBlock: () => string,
  transformers: Transformer[],
): string {
  const exportWith = (escapedCharacters: ReadonlySet<string>, protectionLevels: ProtectionLevels) =>
    runExportPass(exportBlock, newEscapePass(escapedCharacters, protectionLevels));

  const blockTextNodes = $isElementNode(block) ? block.getAllTextNodes() : [];
  const unescapedPass = newEscapePass(new Set(), new Map());
  const unescapedCandidate = runExportPass(exportBlock, unescapedPass);
  const needsProtection = blockTextNodes.some((node) => textNeedsProtection(node.getTextContent()));
  // Nothing in the block's plain text can be read as markup or be unescaped by import.
  if (unescapedPass.specialCharactersSeen.size === 0 && !unescapedPass.markupShapeSeen && !needsProtection) {
    return unescapedCandidate;
  }
  const blockStructures = [$blockStructureSignature(block, markdownFormatMaskFor(transformers))];
  if (candidateImportsAsBlocks(unescapedCandidate, blockStructures, transformers)) return unescapedCandidate;

  // Fix the protection levels with every special character escaped (the escaping most likely to
  // keep the structure), then drop each character's escapes the oracle shows are unnecessary.
  // When no levels round-trip, full escaping at the default levels is kept: it is Lexical's own
  // escaping plus protection and markup-shape escapes, the most faithful text available.
  const allSpecialCharacters = new Set(unescapedPass.specialCharactersSeen);
  const protectionLevels = searchProtectionLevels(
    blockTextNodes,
    (levels) => exportWith(allSpecialCharacters, levels),
    blockStructures,
    transformers,
  );
  if (protectionLevels === null) return exportWith(allSpecialCharacters, new Map());
  const escapedCharacters = new Set(allSpecialCharacters);
  let acceptedCandidate = exportWith(escapedCharacters, protectionLevels);
  for (const character of allSpecialCharacters) {
    escapedCharacters.delete(character);
    const candidate = exportWith(escapedCharacters, protectionLevels);
    if (candidateImportsAsBlocks(candidate, blockStructures, transformers)) {
      acceptedCandidate = candidate;
    } else {
      escapedCharacters.add(character);
    }
  }
  return acceptedCandidate;
}
