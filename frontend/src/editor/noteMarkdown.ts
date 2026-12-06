// Markdown <-> Lexical conversion for note bodies. Edit mode saves whatever the export produces,
// so import followed by export must reproduce the stored text: blank lines are kept as empty
// paragraphs (`shouldPreserveNewLines`) and pipe tables are carried verbatim by PipeTableNode.

import { $convertFromMarkdownString, $convertToMarkdownString, TRANSFORMERS } from '@lexical/markdown';
import type { MultilineElementTransformer, Transformer } from '@lexical/markdown';
import { $createPipeTableNode, $isPipeTableNode, PipeTableNode } from './nodes/PipeTableNode';
import { createPluginCodeTransformer } from './pluginCodeTransformer';

const PRESERVE_BLANK_LINES = true;

const PIPE_TABLE_ROW = /^\s*\|.*\|\s*$/;
const PIPE_TABLE_SEPARATOR = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;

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

/** Transformers for a note body. Plugin-claimed code fences come before the built-in CODE one. */
export function noteMarkdownTransformers(pluginRenderLanguages: string[]): Transformer[] {
  const pluginTransformer = createPluginCodeTransformer(pluginRenderLanguages);
  return pluginTransformer
    ? [PIPE_TABLE_TRANSFORMER, pluginTransformer, ...TRANSFORMERS]
    : [PIPE_TABLE_TRANSFORMER, ...TRANSFORMERS];
}

/** Must run inside `editor.update`. */
export function $importNoteMarkdown(markdown: string, transformers: Transformer[]) {
  $convertFromMarkdownString(markdown, transformers, undefined, PRESERVE_BLANK_LINES);
}

/** Must run inside an editor read or update. */
export function $exportNoteMarkdown(transformers: Transformer[]): string {
  return $convertToMarkdownString(transformers, undefined, PRESERVE_BLANK_LINES);
}
