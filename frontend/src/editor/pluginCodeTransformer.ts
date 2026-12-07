// A Lexical markdown transformer that maps fenced code blocks whose language is claimed by a
// code-block-renderer plugin to a PluginBlockNode (which renders via the plugin). Its start regex
// only matches registered languages, so all other code fences fall through to the built-in CODE
// transformer untouched. Must be listed *before* the default transformers.

import type { MultilineElementTransformer } from '@lexical/markdown';
import { $getState, $setState, createState } from 'lexical';
import { $createPluginBlockNode, $isPluginBlockNode, PluginBlockNode } from './nodes/PluginBlockNode';

/** The code is the lines joined by newlines, which gives '' both for a fence with no lines and for
 *  one holding a single blank line; this flag marks the latter so export writes the blank line. */
const pluginFenceHoldsOneBlankLineState = createState('notePluginFenceHoldsOneBlankLine', {
  parse: (value): boolean => value === true,
});

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/**
 * Build the transformer for the given plugin-claimed languages, or `null` when there are none
 * (so callers can simply spread it in conditionally).
 */
export function createPluginCodeTransformer(
  languages: string[],
): MultilineElementTransformer | null {
  const claimed = new Set(languages.map((l) => l.toLowerCase()));
  if (claimed.size === 0) return null;

  const alternation = [...claimed].map(escapeRegExp).join('|');
  // Mirrors the built-in CODE start regex but restricted to claimed languages: [1]=fence, [2]=lang.
  const regExpStart = new RegExp(`^([ \\t]*\`{3,})(${alternation})[ \\t]?$`, 'i');
  const regExpEnd = /^[ \t]*`{3,}$/;

  return {
    type: 'multiline-element',
    dependencies: [PluginBlockNode],
    export: (node) => {
      if (!$isPluginBlockNode(node)) return null;
      const code = node.getCode();
      const hasCodeLines = code !== '' || $getState(node, pluginFenceHoldsOneBlankLineState);
      return '```' + node.getLanguage() + (hasCodeLines ? '\n' + code : '') + '\n```';
    },
    regExpStart,
    regExpEnd: { optional: true, regExp: regExpEnd },
    replace: (rootNode, children, startMatch, endMatch, linesInBetween) => {
      const language = (startMatch[2] || '').toLowerCase();
      if (!claimed.has(language)) return false; // not ours — let the default CODE transformer run.
      // Only the import path (linesInBetween present, no children) is handled; live typing falls
      // through to the built-in code behavior.
      if (children || !linesInBetween) return false;

      // The first entry is the rest of the opening fence line and the last (when the fence is
      // closed) the text before the closing fence; both regexes anchor to the whole line, so
      // they are always empty. Dropping exactly those keeps blank lines that belong to the code,
      // so export reproduces the block byte for byte. An unclosed fence runs to the end of the
      // note, whose trailing blank lines are not code.
      const lines = linesInBetween.slice(1, endMatch ? -1 : undefined);
      if (!endMatch) {
        while (lines.length > 0 && lines[lines.length - 1].length === 0) lines.pop();
      }

      const pluginNode = $createPluginBlockNode(language, lines.join('\n'));
      if (lines.length === 1 && lines[0] === '') $setState(pluginNode, pluginFenceHoldsOneBlankLineState, true);
      // $importMultiline creates no paragraphs for the fence lines (it skips past them), so the
      // block simply goes at the end of what has been imported so far.
      rootNode.append(pluginNode);
    },
  };
}
