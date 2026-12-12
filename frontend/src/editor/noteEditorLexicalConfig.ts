// Lexical composer configuration for the note body: registered nodes and theme class hooks.

import type { InitialConfigType } from '@lexical/react/LexicalComposer';
import { HeadingNode, QuoteNode } from '@lexical/rich-text';
import { ListNode, ListItemNode } from '@lexical/list';
import { CodeNode, CodeHighlightNode } from '@lexical/code-core';
import { LinkNode } from '@lexical/link';
import { CategoryNode } from './nodes/CategoryNode';
import { ClozeNode } from './nodes/ClozeNode';
import { PluginBlockNode } from './nodes/PluginBlockNode';
import { PipeTableNode } from './nodes/PipeTableNode';

const NOTE_EDITOR_LEXICAL_NODES: InitialConfigType['nodes'] = [
  CategoryNode, ClozeNode, PluginBlockNode, PipeTableNode, HeadingNode, QuoteNode, ListNode, ListItemNode,
  CodeNode, CodeHighlightNode, LinkNode,
];

const NOTE_EDITOR_LEXICAL_THEME: InitialConfigType['theme'] = {
  root: 'lexical-root',
  paragraph: 'lexical-paragraph',
  // Element styling comes from `.prose` on the contentEditable; these classes are hooks only.
  heading: { h1: 'lexical-h1', h2: 'lexical-h2', h3: 'lexical-h3', h4: 'lexical-h4' },
  quote: 'lexical-quote',
  code: 'prose-code-block',
  list: {
    ul: 'lexical-list-ul', ol: 'lexical-list-ol', listitem: 'lexical-listitem',
    // Lexical nests a list inside an extra <li>; without this class that wrapper shows a stray marker.
    nested: { listitem: 'lexical-nested-listitem' },
  },
  text: {
    bold: 'lexical-bold', italic: 'lexical-italic', underline: 'lexical-underline',
    code: 'lexical-code-inline', strikethrough: 'lexical-strikethrough',
  },
};

export function buildNoteEditorLexicalConfig(noteId: string, onError: (error: Error) => void): InitialConfigType {
  return {
    namespace: `note-${noteId}`,
    nodes: NOTE_EDITOR_LEXICAL_NODES,
    onError,
    theme: NOTE_EDITOR_LEXICAL_THEME,
  };
}
