// A markdown pipe table, stored as its exact source lines. The rich-text editor has no table
// model, and treating the rows as paragraphs let the markdown exporter escape and re-format cell
// text (dropping `\|` escapes changes the column structure). The node keeps the source verbatim
// until the user edits it (in the grid or the Source view, see PipeTableBlock), so a save without
// an edit writes the table back unchanged.

import { DecoratorBlockNode } from '@lexical/react/LexicalDecoratorBlockNode';
import type { SerializedDecoratorBlockNode } from '@lexical/react/LexicalDecoratorBlockNode';
import { $getNodeByKey } from 'lexical';
import type { ElementFormatType, LexicalEditor, LexicalNode, NodeKey, Spread } from 'lexical';
import { PipeTableBlock } from './PipeTableBlock';

export type SerializedPipeTableNode = Spread<{ markdown: string }, SerializedDecoratorBlockNode>;

function writePipeTableMarkdown(editor: LexicalEditor, nodeKey: NodeKey, markdown: string) {
  editor.update(() => {
    const node = $getNodeByKey(nodeKey);
    if ($isPipeTableNode(node)) node.setMarkdown(markdown);
  });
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
    return (
      <PipeTableBlock nodeKey={this.getKey()} markdown={this.__markdown} writeMarkdownToNode={writePipeTableMarkdown} />
    );
  }
}

export function $createPipeTableNode(markdown: string): PipeTableNode {
  return new PipeTableNode(markdown);
}

export function $isPipeTableNode(node: LexicalNode | null | undefined): node is PipeTableNode {
  return node instanceof PipeTableNode;
}
