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
// are always escaped (noteMarkupShapeEscapes), in formatted text too. Every candidate also protects
// backslashes and `&#NN;` against import unescaping (noteTextProtection), at a per-node level found
// by round trips when the default is not enough. When no such candidate round-trips, every ASCII
// punctuation character is escaped; if even that fails, the candidate keeping the most text is
// saved (with a warning) rather than nothing, so the note is still written.

import type { TextFormatTransformer, TextMatchTransformer, Transformer } from '@lexical/markdown';
import { $isLinkNode } from '@lexical/link';
import { $isElementNode, $isTextNode } from 'lexical';
import type { LexicalNode, NodeKey, TextFormatType, TextNode } from 'lexical';
import { $blockStructureSignature } from './noteBlockStructure';
import { NOTE_MARKDOWN_ESCAPING_CONFIG } from './noteMarkdownEscapingConfig';
import { $markupShapeEscapes, markupShapeContextFor } from './noteMarkupShapeEscapes';
import { LINK_TEXT_ESCAPED_CHARACTERS } from './noteLinkMarkdownTransformer';
import { candidateImportsAsBlocks, markdownFormatMaskFor, roundTrip } from './noteRoundTripOracle';
import { isFollowedByLineEnd, protectTextForImport, textNeedsProtection } from './noteTextProtection';

/** The characters Lexical's preserve-mode export escapes in plain text. */
const MARKDOWN_SPECIAL_CHARACTERS: readonly string[] = ['*', '_', '`', '~'];
/** Characters a backslash makes literal on import. Backslashes themselves are left to protection. */
const BACKSLASH_ESCAPABLE_ASCII_PUNCTUATION = /[!-/:-@[-`{-~]/;

type ProtectionLevels = ReadonlyMap<NodeKey, number>;

/** Inline code is not unescaped (except at the start of a line); other text once. */
function defaultProtectionLevel(node: TextNode): number {
  return node.hasFormat('code') ? 0 : 1;
}

/** Which special characters the plain-text exporter escapes during one export pass (or every ASCII
 *  punctuation character), which it met, whether it met markup shapes, and the protection levels
 *  that differ from the default. `null` means the exporter stands aside and Lexical's own export
 *  applies. */
interface PlainTextEscapePass {
  escapedCharacters: ReadonlySet<string>;
  escapeAllPunctuation: boolean;
  specialCharactersSeen: Set<string>;
  markupShapeSeen: boolean;
  protectionLevels: ProtectionLevels;
}
let activePlainTextEscapePass: PlainTextEscapePass | null = null;

function newEscapePass(
  escapedCharacters: ReadonlySet<string>,
  protectionLevels: ProtectionLevels,
  escapeAllPunctuation = false,
): PlainTextEscapePass {
  return { escapedCharacters, escapeAllPunctuation, specialCharactersSeen: new Set(), markupShapeSeen: false, protectionLevels };
}

function isEscapableBySweep(character: string): boolean {
  return character !== '\\' && BACKSLASH_ESCAPABLE_ASCII_PUNCTUATION.test(character);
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
  const markupShapeContext = markupShapeContextFor(transformers);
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
      const { escapedIndexes, hasMarkupShape } = $markupShapeEscapes(node, markupShapeContext);
      if (hasMarkupShape) pass.markupShapeSeen = true;
      // Link text: such a character would end, restart or swallow the link (noteLinkMarkdownTransformer).
      const isLinkText = $isLinkNode(node.getParent());
      const isEscapedInLinkText = (character: string) => isLinkText && LINK_TEXT_ESCAPED_CHARACTERS.has(character);
      if (hasMarkdownFormat(node)) {
        // Lexical adds the tags and its full `*_`~` escaping; closing tags may follow the text.
        return exportFormat(node, protectTextForImport(text, protectionLevel, false, (character, index) =>
          escapedIndexes.has(index)
          || (isEscapedInLinkText(character) && !MARKDOWN_SPECIAL_CHARACTERS.includes(character))
          || (pass.escapeAllPunctuation && isEscapableBySweep(character) && !MARKDOWN_SPECIAL_CHARACTERS.includes(character))));
      }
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
          return escapedIndexes.has(index) || isEscapedInLinkText(character)
            || (pass.escapeAllPunctuation && isEscapableBySweep(character));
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

/** Characters of `originalText` the import of `candidate` keeps at the ends of the block's text
 *  (common prefix plus common suffix), less a penalty per extra or missing top-level block. Cheap
 *  on long blocks, unlike an edit distance, and enough to rank a few fallback candidates. */
function preservedTextScore(candidate: string, originalText: string, transformers: Transformer[]): number {
  const { blockStructures, importedTexts } = roundTrip(candidate, transformers);
  const importedText = importedTexts.join('');
  const comparableLength = Math.min(importedText.length, originalText.length);
  let prefixLength = 0;
  while (prefixLength < comparableLength && importedText[prefixLength] === originalText[prefixLength]) prefixLength++;
  let suffixLength = 0;
  while (
    suffixLength < comparableLength - prefixLength
    && importedText[importedText.length - 1 - suffixLength] === originalText[originalText.length - 1 - suffixLength]
  ) suffixLength++;
  return prefixLength + suffixLength - originalText.length * Math.abs(blockStructures.length - 1);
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
  const exportWith = (escapedCharacters: ReadonlySet<string>, protectionLevels: ProtectionLevels, escapeAllPunctuation = false) =>
    runExportPass(exportBlock, newEscapePass(escapedCharacters, protectionLevels, escapeAllPunctuation));

  const blockTextNodes = $isElementNode(block) ? block.getAllTextNodes() : [];
  const unescapedPass = newEscapePass(new Set(), new Map());
  const unescapedCandidate = runExportPass(exportBlock, unescapedPass);
  const needsProtection = blockTextNodes.some((node) => textNeedsProtection(node.getTextContent()));
  // Nothing in the block's text can be read as markup or be unescaped by import.
  if (unescapedPass.specialCharactersSeen.size === 0 && !unescapedPass.markupShapeSeen && !needsProtection) {
    return unescapedCandidate;
  }
  const blockStructures = [$blockStructureSignature(block, markdownFormatMaskFor(transformers))];
  if (candidateImportsAsBlocks(unescapedCandidate, blockStructures, transformers)) return unescapedCandidate;

  // Fix the protection levels with every special character escaped (the escaping most likely to
  // keep the structure), then drop each character's escapes the oracle shows are unnecessary.
  const allSpecialCharacters = new Set(unescapedPass.specialCharactersSeen);
  const protectionLevels = searchProtectionLevels(
    blockTextNodes,
    (levels) => exportWith(allSpecialCharacters, levels),
    blockStructures,
    transformers,
  );
  if (protectionLevels === null) {
    return exportBlockWithMostProtectiveEscaping(block, exportBlock, transformers, {
      blockTextNodes,
      blockStructures,
      exportWith: (levels) => exportWith(allSpecialCharacters, levels, true),
      otherCandidates: [exportWith(allSpecialCharacters, new Map()), unescapedCandidate],
    });
  }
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

/** The block with every ASCII punctuation character escaped, at protection levels found by round
 *  trips. When none round-trip, the candidate (of these and `otherCandidates`) whose import keeps
 *  the most text, with a warning: an imperfect save beats losing the edit. */
function exportBlockWithMostProtectiveEscaping(
  block: LexicalNode,
  exportBlock: () => string,
  transformers: Transformer[],
  search: {
    blockTextNodes: TextNode[];
    blockStructures: readonly string[];
    exportWith: (levels: ProtectionLevels) => string;
    otherCandidates: string[];
  },
): string {
  const protectionLevels = searchProtectionLevels(search.blockTextNodes, search.exportWith, search.blockStructures, transformers);
  if (protectionLevels !== null) return search.exportWith(protectionLevels);
  const candidates = [search.exportWith(new Map()), ...search.otherCandidates, exportBlockWithLexicalEscaping(exportBlock)];
  // Joined like the oracle's imported texts: text nodes only, no line breaks.
  const originalText = search.blockTextNodes.map((node) => node.getTextContent()).join('');
  let bestCandidate = candidates[0];
  let bestScore = preservedTextScore(bestCandidate, originalText, transformers);
  for (const candidate of candidates.slice(1)) {
    const score = preservedTextScore(candidate, originalText, transformers);
    if (score > bestScore) {
      bestCandidate = candidate;
      bestScore = score;
    }
  }
  // No note content in the message: notes may be private.
  console.warn(`Markdown export: no escaping of an edited ${block.getType()} block re-imports exactly; saving the candidate that keeps the most text.`);
  return bestCandidate;
}
