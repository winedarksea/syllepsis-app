// Minimal escaping of plain text on markdown export. Lexical's preserve-mode export backslash-
// escapes every `*`, `_`, `` ` `` and `~` in unformatted text, so saving an edited note rewrote
// `snake_case` as `snake\_case` and `2 * 3` as `2 \* 3`. Here a character is escaped only when
// leaving it bare would re-import as markup. Round trips are the oracle: a candidate block is
// accepted when importing it and exporting with Lexical's full escaping gives the same text as
// exporting the original block with full escaping (that text pins down the block's structure).
// The search works per block and per character (all `*` of a block escaped or none), so a literal
// `\*word\*` keeps both escapes rather than an odd-looking minimal `*word\*`.

import { $convertFromMarkdownString, $convertToMarkdownString } from '@lexical/markdown';
import type { TextFormatTransformer, TextMatchTransformer, Transformer } from '@lexical/markdown';
import { $isTextNode, createEditor } from 'lexical';
import type { Klass, LexicalEditor, LexicalNode, TextFormatType, TextNode } from 'lexical';

export const NOTE_MARKDOWN_ESCAPING_CONFIG = {
  /** Verdicts cached per transformer set; cleared wholesale when full. */
  maximumCachedRoundTripVerdicts: 2000,
} as const;

const PRESERVE_BLANK_LINES = true;
/** The characters Lexical's preserve-mode export escapes in plain text. */
const MARKDOWN_SPECIAL_CHARACTERS: readonly string[] = ['*', '_', '`', '~'];

/** Which special characters the plain-text exporter escapes during one export pass, and which it
 *  met. `null` means the plain-text exporter stands aside and Lexical's own (full) escaping
 *  applies. */
interface PlainTextEscapePass {
  escapedCharacters: ReadonlySet<string>;
  specialCharactersSeen: Set<string>;
}
let activePlainTextEscapePass: PlainTextEscapePass | null = null;

interface RoundTripOracle {
  scratchEditor: LexicalEditor;
  verdictByCandidateAndReference: Map<string, boolean>;
}
const roundTripOracleByTransformers = new WeakMap<Transformer[], RoundTripOracle>();

/** Text-match transformer that exports unformatted text nodes with the escapes chosen by the
 *  active pass. Listed last so real text-match transformers (links) keep priority. */
export function createPlainTextExportTransformer(transformers: Transformer[]): TextMatchTransformer {
  const markdownFormats = new Set<TextFormatType>(
    transformers
      .filter((transformer): transformer is TextFormatTransformer => transformer.type === 'text-format')
      .flatMap((transformer) => transformer.format),
  );
  const isPlainText = (node: LexicalNode): node is TextNode =>
    $isTextNode(node) && ![...markdownFormats].some((format) => node.hasFormat(format));
  return {
    type: 'text-match',
    dependencies: [],
    regExp: /(?!)/,
    export: (node, _exportChildren, exportFormat) => {
      const pass = activePlainTextEscapePass;
      if (pass === null || !isPlainText(node)) return null;
      // Exporting empty text emits only the closing tags still owed by earlier formatted siblings
      // and updates Lexical's open-tag bookkeeping exactly as exporting this node would.
      const closingTagsOwedByPreviousSiblings = exportFormat(node, '');
      let escapedText = '';
      for (const character of node.getTextContent()) {
        if (MARKDOWN_SPECIAL_CHARACTERS.includes(character)) {
          pass.specialCharactersSeen.add(character);
          if (pass.escapedCharacters.has(character)) escapedText += '\\';
        }
        escapedText += character;
      }
      return closingTagsOwedByPreviousSiblings + escapedText;
    },
  };
}

function runExportPass(
  exportBlock: () => string,
  pass: PlainTextEscapePass | null,
): string {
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
      verdictByCandidateAndReference: new Map(),
    };
    roundTripOracleByTransformers.set(transformers, oracle);
  }
  return oracle;
}

/** True when `candidate` re-imports to a block whose fully escaped export is `reference`. */
function candidateRoundTripsToReference(
  candidate: string,
  reference: string,
  transformers: Transformer[],
): boolean {
  const oracle = roundTripOracleFor(transformers);
  const cacheKey = `${candidate}\u0000${reference}`;
  const cachedVerdict = oracle.verdictByCandidateAndReference.get(cacheKey);
  if (cachedVerdict !== undefined) return cachedVerdict;
  let reExported = '';
  // A separate editor, so the oracle never touches the note being exported. Lexical saves and
  // restores its active-editor state around this nested update.
  oracle.scratchEditor.update(() => {
    $convertFromMarkdownString(candidate, transformers, undefined, PRESERVE_BLANK_LINES);
    reExported = $convertToMarkdownString(transformers, undefined, PRESERVE_BLANK_LINES);
  }, { discrete: true });
  const verdict = reExported === reference;
  if (oracle.verdictByCandidateAndReference.size >= NOTE_MARKDOWN_ESCAPING_CONFIG.maximumCachedRoundTripVerdicts) {
    oracle.verdictByCandidateAndReference.clear();
  }
  oracle.verdictByCandidateAndReference.set(cacheKey, verdict);
  return verdict;
}

/**
 * Export one top-level block with as few escapes as round trips allow. `exportBlock` runs the
 * block through the export transformers; it is called several times with different escape passes.
 * `transformers` are the plain note transformers, used by the oracle for import and reference.
 */
export function exportBlockWithMinimalEscaping(exportBlock: () => string, transformers: Transformer[]): string {
  const fullyEscapedReference = runExportPass(exportBlock, null);
  const unescapedPass: PlainTextEscapePass = { escapedCharacters: new Set(), specialCharactersSeen: new Set() };
  const unescapedCandidate = runExportPass(exportBlock, unescapedPass);
  if (unescapedPass.specialCharactersSeen.size === 0) return unescapedCandidate;
  if (candidateRoundTripsToReference(unescapedCandidate, fullyEscapedReference, transformers)) return unescapedCandidate;
  // Some characters need escapes. Start from full escaping (only if it round-trips itself, else
  // keep Lexical's output as before) and drop each character's escapes the oracle shows are
  // unnecessary.
  if (!candidateRoundTripsToReference(fullyEscapedReference, fullyEscapedReference, transformers)) return fullyEscapedReference;
  const escapedCharacters = new Set(unescapedPass.specialCharactersSeen);
  let acceptedCandidate = fullyEscapedReference;
  for (const character of unescapedPass.specialCharactersSeen) {
    escapedCharacters.delete(character);
    const candidate = runExportPass(exportBlock, { escapedCharacters, specialCharactersSeen: new Set() });
    if (candidateRoundTripsToReference(candidate, fullyEscapedReference, transformers)) {
      acceptedCandidate = candidate;
    } else {
      escapedCharacters.add(character);
    }
  }
  return acceptedCandidate;
}
