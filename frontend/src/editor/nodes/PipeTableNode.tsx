/* eslint-disable react-refresh/only-export-components -- Lexical node file: mixes a class, helper fns, and an internal React component by design */
// A markdown pipe table kept verbatim. The rich-text editor has no table model, and treating the
// rows as paragraphs let the markdown exporter escape and re-format cell text (dropping `\|`
// escapes changes the column structure). This node stores the exact source lines and edits them
// as plain text, so every edit-mode save writes the table back unchanged.

import { DecoratorBlockNode } from '@lexical/react/LexicalDecoratorBlockNode';
import type { SerializedDecoratorBlockNode } from '@lexical/react/LexicalDecoratorBlockNode';
import { useLexicalComposerContext } from '@lexical/react/LexicalComposerContext';
import { $getNodeByKey } from 'lexical';
import type { ElementFormatType, LexicalNode, NodeKey, Spread } from 'lexical';
import { useEffect, useRef } from 'react';

export type SerializedPipeTableNode = Spread<{ markdown: string }, SerializedDecoratorBlockNode>;

// Lexical listens on its root element, so keys typed here would otherwise also be handled as
// editor input. Stopped on the textarea itself, which is why the value is read natively too.
const EVENTS_KEPT_FROM_THE_EDITOR = [
  'keydown', 'keyup', 'keypress', 'beforeinput', 'paste', 'cut', 'copy', 'drop', 'dragstart',
  'compositionstart', 'compositionupdate', 'compositionend',
];

function PipeTableBlock({ nodeKey, markdown }: { nodeKey: NodeKey; markdown: string }) {
  const [editor] = useLexicalComposerContext();
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    const textarea = textareaRef.current;
    if (!textarea) return;
    const keepFromEditor = (event: Event) => event.stopPropagation();
    const commitTypedText = (event: Event) => {
      event.stopPropagation();
      const typed = textarea.value;
      editor.update(() => {
        const node = $getNodeByKey(nodeKey);
        if ($isPipeTableNode(node)) node.setMarkdown(typed);
      });
    };
    for (const type of EVENTS_KEPT_FROM_THE_EDITOR) textarea.addEventListener(type, keepFromEditor);
    textarea.addEventListener('input', commitTypedText);
    return () => {
      for (const type of EVENTS_KEPT_FROM_THE_EDITOR) textarea.removeEventListener(type, keepFromEditor);
      textarea.removeEventListener('input', commitTypedText);
    };
  }, [editor, nodeKey]);

  // Uncontrolled so a re-render after each committed keystroke never moves the caret; only an
  // outside change (undo) is written back.
  useEffect(() => {
    const textarea = textareaRef.current;
    if (textarea && textarea.value !== markdown) textarea.value = markdown;
  }, [markdown]);

  return (
    <div className="pipe-table-block" contentEditable={false}>
      <textarea
        ref={textareaRef}
        className="pipe-table-source"
        defaultValue={markdown}
        rows={Math.max(2, markdown.split('\n').length)}
        spellCheck={false}
        aria-label="Markdown table"
      />
    </div>
  );
}

export class PipeTableNode extends DecoratorBlockNode {
  __markdown: string;

  static getType() { return 'pipe-table'; }

  static clone(node: PipeTableNode): PipeTableNode {
    return new PipeTableNode(node.__markdown, node.__format, node.__key);
  }

  static importJSON(data: SerializedPipeTableNode): PipeTableNode {
    return new PipeTableNode(data.markdown, data.format);
  }

  constructor(markdown: string, format?: ElementFormatType, key?: NodeKey) {
    super(format, key);
    this.__markdown = markdown;
  }

  exportJSON(): SerializedPipeTableNode {
    return { ...super.exportJSON(), type: 'pipe-table', version: 1, markdown: this.__markdown };
  }

  getMarkdown(): string { return this.getLatest().__markdown; }

  setMarkdown(markdown: string) {
    this.getWritable().__markdown = markdown;
  }

  getTextContent(): string { return this.getLatest().__markdown; }

  decorate() {
    return <PipeTableBlock nodeKey={this.getKey()} markdown={this.__markdown} />;
  }
}

export function $createPipeTableNode(markdown: string): PipeTableNode {
  return new PipeTableNode(markdown);
}

export function $isPipeTableNode(node: LexicalNode | null | undefined): node is PipeTableNode {
  return node instanceof PipeTableNode;
}
