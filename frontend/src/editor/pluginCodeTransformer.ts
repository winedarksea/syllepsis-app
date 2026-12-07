// A Lexical markdown transformer that maps fenced code blocks whose language is claimed by a
// code-block-renderer plugin to a PluginBlockNode (which renders via the plugin). Its start regex
// only matches registered languages, so all other code fences fall through to the built-in CODE
// transformer untouched. Must be listed *before* the default transformers.

import type { MultilineElementTransformer } from '@lexical/markdown';
import { $getState, $setState, createState } from 'lexical';
import { $createPluginBlockNode, $isPluginBlockNode, PluginBlockNode } from './nodes/PluginBlockNode';
import { closingFenceRegExp, fenceForCode } from './markdownFences';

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

  return {
    type: 'multiline-element',
    dependencies: [PluginBlockNode],
    export: (node) => {
      if (!$isPluginBlockNode(node)) return null;
      const code = node.getCode();
      const hasCodeLines = code !== '' || $getState(node, pluginFenceHoldsOneBlankLineState);
      // A code line of only backticks would close a ``` fence early; a longer fence keeps it code.
      const fence = fenceForCode(code);
      return fence + node.getLanguage() + (hasCodeLines ? '\n' + code : '') + '\n' + fence;
    },
    regExpStart,
    regExpEnd: { optional: true, regExp: closingFenceRegExp(3) },
    // Import is handled here so a fence closes only on a line with at least as many backticks as
    // it opened with (as Lexical's CODE does), which is what lets export use longer fences.
    handleImportAfterStartMatch: ({ lines, rootNode, startLineIndex, startMatch }) => {
      const language = (startMatch[2] || '').toLowerCase();
      if (!claimed.has(language)) return null; // not ours — let the default CODE transformer run.
      const closingFence = closingFenceRegExp(startMatch[1].trim().length);
      let closingLineIndex = -1;
      for (let lineIndex = startLineIndex + 1; lineIndex < lines.length; lineIndex++) {
        if (closingFence.test(lines[lineIndex])) { closingLineIndex = lineIndex; break; }
      }
      // Every line between the fences is code, blank ones included, so export reproduces the block
      // byte for byte. An unclosed fence runs to the end of the note, whose trailing blank lines
      // are not code.
      const codeLines = lines.slice(startLineIndex + 1, closingLineIndex === -1 ? undefined : closingLineIndex);
      if (closingLineIndex === -1) {
        while (codeLines.length > 0 && codeLines[codeLines.length - 1].length === 0) codeLines.pop();
      }
      const pluginNode = $createPluginBlockNode(language, codeLines.join('\n'));
      if (codeLines.length === 1 && codeLines[0] === '') $setState(pluginNode, pluginFenceHoldsOneBlankLineState, true);
      rootNode.append(pluginNode);
      return [true, closingLineIndex === -1 ? lines.length - 1 : closingLineIndex];
    },
    // Live typing falls through to the built-in code behavior.
    replace: () => false,
  };
}
