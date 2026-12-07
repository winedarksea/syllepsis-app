// Shared helpers for the note markdown test files: a note editor with every node the markdown
// transformers create, export, import-then-export, and structural comparison of edits.
import { $getRoot, createEditor } from 'lexical';
import type { LexicalEditor } from 'lexical';
import { HeadingNode, QuoteNode } from '@lexical/rich-text';
import { ListItemNode, ListNode } from '@lexical/list';
import { CodeHighlightNode, CodeNode } from '@lexical/code-core';
import { LinkNode } from '@lexical/link';
import { PipeTableNode } from './nodes/PipeTableNode';
import { PluginBlockNode } from './nodes/PluginBlockNode';
import { $exportNoteMarkdown, $importNoteMarkdown, noteMarkdownTransformers } from './noteMarkdown';
import { $blockStructureSignature, markdownFormatMask } from './noteBlockStructure';

export function createNoteEditor(): LexicalEditor {
  return createEditor({
    nodes: [HeadingNode, QuoteNode, ListNode, ListItemNode, CodeNode, CodeHighlightNode, LinkNode, PluginBlockNode, PipeTableNode],
    onError: (error) => { throw error; },
  });
}

export function exportEditor(editor: LexicalEditor, transformers = noteMarkdownTransformers([])): string {
  let exported = '';
  editor.getEditorState().read(() => { exported = $exportNoteMarkdown(transformers); });
  return exported;
}

export function roundTrip(markdown: string, pluginRenderLanguages: string[] = []): string {
  const editor = createNoteEditor();
  const transformers = noteMarkdownTransformers(pluginRenderLanguages);
  editor.update(() => $importNoteMarkdown(markdown, transformers), { discrete: true });
  return exportEditor(editor, transformers);
}

/** The structural signature of every top-level block of the editor. */
export function blockStructures(editor: LexicalEditor, pluginRenderLanguages: string[] = []): string[] {
  const formatMask = markdownFormatMask(noteMarkdownTransformers(pluginRenderLanguages));
  return editor.getEditorState().read(() => $getRoot().getChildren().map((block) => $blockStructureSignature(block, formatMask)));
}

/** Imports `markdown`, lets `edit` change the editor (inside the same update), and returns the
 *  export with the block structures of the edited editor and of the export re-imported. */
export function editAndReimportStructures(markdown: string, edit: () => void, pluginRenderLanguages: string[] = []) {
  const transformers = noteMarkdownTransformers(pluginRenderLanguages);
  const editor = createNoteEditor();
  editor.update(() => { $importNoteMarkdown(markdown, transformers); edit(); }, { discrete: true });
  const exported = exportEditor(editor, transformers);
  const reimported = createNoteEditor();
  reimported.update(() => $importNoteMarkdown(exported, transformers), { discrete: true });
  return {
    exported,
    editedStructures: blockStructures(editor, pluginRenderLanguages),
    reimportedStructures: blockStructures(reimported, pluginRenderLanguages),
  };
}
