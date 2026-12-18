// Edit mode's "Compare with draft" target (draftPassageTarget.ts): the section is a run of top-level
// blocks read as the text Edit mode shows, and a passage goes in as blocks parsed from its markdown
// with the note's own transformers, so it saves as the same markdown any typed text would.

import { $convertFromMarkdownString, type Transformer } from '@lexical/markdown';
import { $isHeadingNode } from '@lexical/rich-text';
import {
  $createParagraphNode, $createRangeSelection, $getNodeByKey, $getRoot, $setSelection, UNDO_COMMAND,
  type LexicalEditor, type LexicalNode, type PointType, type RangeSelection,
} from 'lexical';
import type { DraftChangeOutcome, DraftPassageTarget, DraftSnapshot, DraftSpan } from './draftPassageTarget';

/** How Edit mode's text joins two blocks (Lexical's own `getTextContent` separator). */
const BLOCK_TEXT_SEPARATOR = '\n\n';

function headingLevel(node: LexicalNode): number | null {
  return $isHeadingNode(node) ? Number(node.getTag().slice(1)) : null;
}

/** The top-level blocks of the heading section holding `block` (see draftPassageTarget.ts). */
function $sectionBlocks(block: LexicalNode): LexicalNode[] {
  const blocks = $getRoot().getChildren();
  const blockIndex = Math.max(0, blocks.findIndex((candidate) => candidate.is(block)));
  let startIndex = 0;
  let level: number | null = null;
  for (let index = blockIndex; index >= 0; index--) {
    level = headingLevel(blocks[index]);
    if (level !== null) {
      startIndex = index;
      break;
    }
  }
  const nextIndex = blocks.findIndex((candidate, index) => {
    const candidateLevel = index > startIndex ? headingLevel(candidate) : null;
    return candidateLevel !== null && (level === null || candidateLevel <= level);
  });
  return blocks.slice(startIndex, nextIndex < 0 ? blocks.length : nextIndex);
}

function startPointOf(selection: RangeSelection): PointType {
  return selection.isBackward() ? selection.focus : selection.anchor;
}

/** The text from the start of `block` to `point`, as a selection over it reads. */
function $textBefore(block: LexicalNode, point: PointType): string {
  const range = $createRangeSelection();
  range.anchor.set(block.getKey(), 0, 'element');
  range.focus.set(point.key, point.offset, point.type);
  return range.getTextContent();
}

function endPointOf(selection: RangeSelection): PointType {
  return selection.isBackward() ? selection.anchor : selection.focus;
}

/** The top-level block an inserted passage goes after; null on an empty root. */
function $blockOf(point: PointType): LexicalNode | null {
  return point.getNode().getTopLevelElement() ?? $getRoot().getLastChild();
}

function $snapshotOf(selection: RangeSelection): DraftSnapshot {
  const selectedText = selection.getTextContent();
  const start = startPointOf(selection);
  const startBlock = start.getNode().getTopLevelElement() ?? $getRoot().getFirstChild();
  if (!startBlock) return { selectedText, sectionText: '', spanInSection: null, insertionPoint: null };
  const section = $sectionBlocks(startBlock);
  const sectionText = section.map((block) => block.getTextContent()).join(BLOCK_TEXT_SEPARATOR);
  const blocksBefore = section.slice(0, section.findIndex((block) => block.is(startBlock)));
  const prefix = [...blocksBefore.map((block) => block.getTextContent()), $textBefore(startBlock, start)]
    .join(BLOCK_TEXT_SEPARATOR);
  const span: DraftSpan = { start: prefix.length, end: prefix.length + selectedText.length };
  // Only a span that reads back as the selection is trusted for the preview's context.
  const spanFits = sectionText.slice(span.start, span.end) === selectedText;
  const endBlock = $blockOf(endPointOf(selection));
  const endBlockIndex = section.findIndex((block) => endBlock !== null && block.is(endBlock));
  const insertionPoint = endBlockIndex < 0
    ? null
    : section.slice(0, endBlockIndex + 1).map((block) => block.getTextContent()).join(BLOCK_TEXT_SEPARATOR).length;
  return { selectedText, sectionText, spanInSection: spanFits ? span : null, insertionPoint };
}

/** Blocks parsed from `markdown`, not yet attached. Must run in an update. */
function $blocksFromMarkdown(markdown: string, transformers: Transformer[]): LexicalNode[] {
  const holder = $createParagraphNode();
  // The import moves the selection into what it built; the caller sets its own afterwards.
  $setSelection(null);
  $convertFromMarkdownString(markdown, transformers, holder);
  return holder.getChildren();
}

/** Every node of the captured selection still exists and holds the text it held then. */
function $pointsStillHold(selection: RangeSelection, pointTexts: readonly string[]): boolean {
  return [selection.anchor, selection.focus].every((point, index) => {
    const node = $getNodeByKey(point.key);
    return node !== null && node.isAttached() && node.getTextContent() === pointTexts[index];
  });
}

function rootJsonOf(editor: LexicalEditor): string {
  return JSON.stringify(editor.getEditorState().toJSON().root);
}

/** Must run inside an editor read or update, with `caret` the current selection. */
export function $captureLexicalDraftPassageTarget(
  editor: LexicalEditor, caret: RangeSelection, transformers: Transformer[],
): DraftPassageTarget {
  const captured = caret.clone();
  const snapshot = $snapshotOf(captured);
  const pointTexts = [captured.anchor, captured.focus].map((point) => point.getNode().getTextContent());

  const change = (markdown: string, kind: 'insert' | 'replace'): DraftChangeOutcome => {
    if (!editor.isEditable() || editor.getRootElement()?.isConnected !== true) return { applied: false };
    let lastInsertedKey: string | null = null;
    // Discrete: one committed update, one history entry, read by the save path right after.
    editor.update(() => {
      if (!$pointsStillHold(captured, pointTexts) || captured.getTextContent() !== snapshot.selectedText) return;
      const blocks = $blocksFromMarkdown(markdown, transformers);
      const lastBlock = blocks.at(-1);
      if (!lastBlock) return;
      if (kind === 'insert') {
        let previous = $blockOf(endPointOf(captured));
        for (const block of blocks) {
          if (previous) previous.insertAfter(block);
          else $getRoot().append(block);
          previous = block;
        }
        lastBlock.selectEnd();
      } else {
        // Lexical's paste path: the first block joins the text before the selection, as pasted
        // words would, and the rest follow as blocks.
        const selection = captured.clone();
        $setSelection(selection);
        selection.insertNodes(blocks);
      }
      lastInsertedKey = lastBlock.getKey();
    }, { discrete: true });
    if (lastInsertedKey === null) return { applied: false };
    editor.getElementByKey(lastInsertedKey)?.scrollIntoView?.({ block: 'nearest' });
    const rootAfter = rootJsonOf(editor);
    return {
      applied: true,
      undo: () => {
        if (rootJsonOf(editor) !== rootAfter) return false;
        editor.dispatchCommand(UNDO_COMMAND, undefined);
        return true;
      },
    };
  };

  return {
    snapshot,
    insertMarkdown: (markdown) => change(markdown, 'insert'),
    replaceSelection: (markdown) => (captured.isCollapsed() ? { applied: false } : change(markdown, 'replace')),
  };
}
