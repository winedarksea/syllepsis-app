// "Insert table" from the toolbar: adds an empty markdown pipe table as its own block. It goes
// after the block holding the caret (never splits it, so no typed text moves), or replaces that
// block when it is an empty paragraph. A paragraph follows the table when nothing else does, so
// the user can keep writing below it.

import { $createParagraphNode, $getRoot, $getSelection, $isElementNode, $isParagraphNode, $isRangeSelection } from 'lexical';
import type { LexicalNode } from 'lexical';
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
  let blockAfterTable = table.getNextSibling();
  if (!blockAfterTable) {
    blockAfterTable = $createParagraphNode();
    table.insertAfter(blockAfterTable);
  }
  // Moves the caret off the block it was in, so the next keystroke can't land back above the table.
  if ($isElementNode(blockAfterTable)) blockAfterTable.selectStart();
  return table;
}
