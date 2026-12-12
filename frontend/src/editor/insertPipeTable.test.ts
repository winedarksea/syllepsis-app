import { describe, expect, it } from 'vitest';
import { $createParagraphNode, $createTextNode, $getRoot, $getSelection, $isRangeSelection, createEditor } from 'lexical';
import { $isPipeTableNode, PipeTableNode } from './nodes/PipeTableNode';
import { $insertEmptyPipeTable, newPipeTableMarkdown } from './insertPipeTable';
import { parsePipeTable } from './pipeTableMarkdown';

function editorWithParagraphs(texts: string[], caretParagraphIndex: number) {
  const editor = createEditor({ nodes: [PipeTableNode], onError: (error) => { throw error; } });
  editor.update(() => {
    const paragraphs = texts.map((text) => {
      const paragraph = $createParagraphNode();
      if (text) paragraph.append($createTextNode(text));
      return paragraph;
    });
    $getRoot().clear().append(...paragraphs);
    paragraphs[caretParagraphIndex].selectEnd();
  }, { discrete: true });
  return editor;
}

function blockSummary(editor: ReturnType<typeof createEditor>): string[] {
  return editor.getEditorState().read(() => $getRoot().getChildren().map((child) => (
    $isPipeTableNode(child) ? '[table]' : child.getTextContent()
  )));
}

describe('newPipeTableMarkdown', () => {
  it('is a table the grid opens, with a labelled header and empty body rows', () => {
    const table = parsePipeTable(newPipeTableMarkdown());
    expect(table?.rows).toEqual([['Column 1', 'Column 2', 'Column 3'], ['', '', ''], ['', '', '']]);
  });
});

describe('$insertEmptyPipeTable', () => {
  it('inserts after the caret paragraph without splitting its text, and adds a paragraph below', () => {
    const editor = editorWithParagraphs(['first', 'second'], 0);
    editor.update(() => { $insertEmptyPipeTable(); }, { discrete: true });
    expect(blockSummary(editor)).toEqual(['first', '[table]', 'second']);
  });

  it('replaces an empty paragraph and leaves the caret in a new paragraph after the table', () => {
    const editor = editorWithParagraphs(['intro', ''], 1);
    editor.update(() => { $insertEmptyPipeTable(); }, { discrete: true });
    expect(blockSummary(editor)).toEqual(['intro', '[table]', '']);
    const caretBlockIndex = editor.getEditorState().read(() => {
      const selection = $getSelection();
      return $isRangeSelection(selection) ? selection.focus.getNode().getTopLevelElement()?.getIndexWithinParent() : null;
    });
    expect(caretBlockIndex).toBe(2);
  });
});
