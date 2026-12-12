// "Insert table" from the toolbar: adds an empty markdown pipe table as its own block. It goes
// after the block holding the caret (never splits it, so no typed text moves), or replaces that
// block when it is an empty paragraph. The caret ends in the block below the table, adding an
// empty paragraph when nothing text-editable follows, so the user can keep writing below it.

import { $createParagraphNode, $getRoot, $getSelection, $isElementNode, $isParagraphNode, $isRangeSelection } from 'lexical';
import type { ElementNode, LexicalNode } from 'lexical';
import { $createPipeTableNode } from './nodes/PipeTableNode';
import type { PipeTableNode } from './nodes/PipeTableNode';
import { serializePipeTable } from './pipeTableMarkdown';
import type { PipeTableColumnAlignment } from './pipeTableMarkdown';

export const NEW_PIPE_TABLE_TEMPLATE = {
  columnCount: 3,
  /** Rows under the header. */
  bodyRowCount: 2,
  headerLabelPrefix: 'Column',
  alignment: 'none' as PipeTableColumnAlignment,
};

/** Header labels count from 1, as the grid's cell labels do. */
const FIRST_COLUMN_NUMBER = 1;

export function newPipeTableMarkdown(): string {
  const { columnCount, bodyRowCount, headerLabelPrefix, alignment } = NEW_PIPE_TABLE_TEMPLATE;
  const header = Array.from({ length: columnCount }, (_, index) => `${headerLabelPrefix} ${index + FIRST_COLUMN_NUMBER}`);
  const bodyRows = Array.from({ length: bodyRowCount }, () => Array<string>(columnCount).fill(''));
  return serializePipeTable({
    rows: [header, ...bodyRows],
    alignments: Array<PipeTableColumnAlignment>(columnCount).fill(alignment),
  });
}

function topLevelBlockAtCaret(): LexicalNode | null {
  const selection = $getSelection();
  if (!$isRangeSelection(selection)) return null;
  return selection.focus.getNode().getTopLevelElement();
}

/** Call inside `editor.update`. Returns the inserted node. */
export function $insertEmptyPipeTable(): PipeTableNode {
  const table = $createPipeTableNode(newPipeTableMarkdown());
  const blockAtCaret = topLevelBlockAtCaret();
  if (!blockAtCaret) {
    $getRoot().append(table);
  } else if ($isParagraphNode(blockAtCaret) && blockAtCaret.getTextContentSize() === 0) {
    blockAtCaret.replace(table);
  } else {
    blockAtCaret.insertAfter(table);
  }
  // The caret moves below the table, so the next keystroke can't land back in the block above it.
  // A decorator (image, another table) can't hold a text caret, so an empty paragraph goes before it.
  const nextBlock = table.getNextSibling();
  let blockForCaret: ElementNode;
  if ($isElementNode(nextBlock)) {
    blockForCaret = nextBlock;
  } else {
    blockForCaret = $createParagraphNode();
    table.insertAfter(blockForCaret);
  }
  blockForCaret.selectStart();
  return table;
}
