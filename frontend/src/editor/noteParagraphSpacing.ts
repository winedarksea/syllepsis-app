// Paragraph spacing between Lexical blocks and the stored markdown. Enter makes a new paragraph,
// which is a blank line on disk; Shift+Enter makes a LineBreakNode, a single newline on disk.
//
// Preserve-mode import turns every line into its own block, so the file "a\nb" arrives as two
// paragraphs and "a\n\nb" as two paragraphs around an empty one. The import normalisation below
// maps that onto the editor model, and `blockSeparatorPrefix` is its exact inverse on export, so
// the newlines between blocks come back exactly as they were read. (This covers spacing only: the
// text of a block is reproduced by noteBlockSourceMemo while the block is unedited, and an edited
// block is written canonically, e.g. "1. a\n1. b" renumbers and redundant escapes are dropped.) The mapping:
// - adjacent plain paragraphs (k = 0 blank lines) join with a LineBreakNode;
// - any other adjacent pair (heading, list, quote, code, table...) keeps two blocks, and the second
//   is flagged `tightBefore` so export writes one newline instead of a blank line. The flag names
//   the block it was tight against, so a block the user later puts between them (Enter after a
//   heading) gets ordinary paragraph spacing on both sides;
// - k >= 1 blank lines drop one empty paragraph, since the paragraph boundary itself is one blank
//   line on export. Exception: two lists of the same type would merge into one list once nothing
//   separates them (ListNode's transform), so there every empty paragraph stays and the second
//   list is flagged `tightBefore` instead.
// Empty paragraphs before the first or after the last non-empty block stay as they are (one
// newline each). Whitespace-only lines are text, not blank lines.

import {
  $createLineBreakNode,
  $getState,
  $isParagraphNode,
  $isTextNode,
  $setState,
  createState,
} from 'lexical';
import type { ElementNode, LexicalNode } from 'lexical';
import { $isListNode } from '@lexical/list';

/** Set on a block whose source had no blank line before it: the key of the block it followed on
 *  the next line. Kept in the editor state so it survives edits and undo; pasted copies drop it. */
const tightBeforeState = createState('noteTightBefore', {
  parse: (value): string | null => (typeof value === 'string' ? value : null),
  resetOnCopyNode: true,
});

/** An empty paragraph is a blank line in the source. Import leaves an empty text node in it. */
export function isEmptyParagraphBlock(node: LexicalNode): boolean {
  return $isParagraphNode(node)
    && node.getChildren().every((child) => $isTextNode(child) && child.getTextContent() === '');
}

function wouldMergeAsAdjacentLists(firstBlock: LexicalNode, secondBlock: LexicalNode): boolean {
  return $isListNode(firstBlock) && $isListNode(secondBlock) && firstBlock.getListType() === secondBlock.getListType();
}

/** Must run inside `editor.update`, right after the preserve-mode markdown import. */
export function $normalizeParagraphSpacingAfterImport(root: ElementNode): void {
  let previousNonEmptyBlock: LexicalNode | null = null;
  let emptyParagraphsSincePreviousBlock: LexicalNode[] = [];
  for (const block of root.getChildren()) {
    if (isEmptyParagraphBlock(block)) {
      emptyParagraphsSincePreviousBlock.push(block);
      continue;
    }
    if (previousNonEmptyBlock !== null) {
      if (emptyParagraphsSincePreviousBlock.length > 0 && wouldMergeAsAdjacentLists(previousNonEmptyBlock, block)) {
        $setState(block, tightBeforeState, previousNonEmptyBlock.getKey());
      } else if (emptyParagraphsSincePreviousBlock.length > 0) {
        emptyParagraphsSincePreviousBlock[0].remove();
      } else if ($isParagraphNode(previousNonEmptyBlock) && $isParagraphNode(block)) {
        previousNonEmptyBlock.append($createLineBreakNode(), ...block.getChildren());
        block.remove();
        continue;
      } else {
        $setState(block, tightBeforeState, previousNonEmptyBlock.getKey());
      }
    }
    previousNonEmptyBlock = block;
    emptyParagraphsSincePreviousBlock = [];
  }
}

/** Text written before a top-level block on export, on top of the single newline Lexical puts
 *  between every pair of top-level blocks: one more newline turns that into a blank line between
 *  two non-empty blocks, unless the block is still tight against the block before it. Must run in
 *  a read/update. */
export function blockSeparatorPrefix(block: LexicalNode): string {
  if (isEmptyParagraphBlock(block)) return '';
  for (let sibling = block.getPreviousSibling(); sibling !== null; sibling = sibling.getPreviousSibling()) {
    if (!isEmptyParagraphBlock(sibling)) {
      return $getState(block, tightBeforeState) === sibling.getKey() ? '' : '\n';
    }
  }
  return '';
}
