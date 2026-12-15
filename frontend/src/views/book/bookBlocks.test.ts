import { describe, expect, it } from 'vitest';
import { groupRenderItemsIntoBlocks } from './bookBlocks';
import type { PriorKind, RenderItem } from '../../types';

function heading(text: string, category: string, level = 2, depth = 0): RenderItem {
  return { kind: 'heading', level, depth, text, category };
}

function note(id: string, join: PriorKind = 'new_paragraph'): RenderItem {
  return {
    kind: 'note', id, title: id, summary: '', body: id, join,
    list_depth: 0, indented: false, numbered: false, pin_locked: false,
  };
}

describe('groupRenderItemsIntoBlocks', () => {
  it('keeps a same_paragraph note in its prior note\'s block so windowing never splits a paragraph', () => {
    const { blocks } = groupRenderItemsIntoBlocks([
      note('a'), note('b', 'same_paragraph'), note('c', 'same_paragraph'), note('d'),
    ]);
    expect(blocks.map((block) => block.kind === 'paragraph' ? block.notes.map((n) => n.id) : block.kind))
      .toEqual([['a', 'b', 'c'], ['d']]);
  });

  it('starts a new block for a same_paragraph note that directly follows a heading', () => {
    const { blocks } = groupRenderItemsIntoBlocks([heading('One', 'one'), note('a', 'same_paragraph')]);
    expect(blocks.map((block) => block.kind)).toEqual(['heading', 'paragraph']);
  });

  it('points each contents entry at its heading block and keeps heading ids unique', () => {
    const { blocks, tocEntries } = groupRenderItemsIntoBlocks([
      heading('Work Log', 'work log'), note('a'), note('b'),
      heading('Untitled', ''), heading('Work-Log', 'work-log'),
    ]);
    expect(tocEntries.map((entry) => [entry.headingId, entry.blockIndex])).toEqual([
      ['bv-h-work-log', 0],
      ['bv-h-1', 3],
      ['bv-h-work-log-2', 4],
    ]);
    expect(new Set(blocks.map((block) => block.key)).size).toBe(blocks.length);
  });

  it('carries each heading\'s tree depth into its contents entry', () => {
    const { tocEntries } = groupRenderItemsIntoBlocks([
      heading('House', 'house', 2, 0), heading('Kitchen', 'house/kitchen', 3, 1), heading('Sink', 'house/kitchen/sink', 4, 2),
    ]);
    expect(tocEntries.map((entry) => entry.depth)).toEqual([0, 1, 2]);
  });

  it('lists each note under the heading right above it, with the block that holds it', () => {
    const { tocEntries } = groupRenderItemsIntoBlocks([
      note('loose'), heading('House', 'house'), note('a'), note('b', 'same_paragraph'),
      heading('Kitchen', 'house/kitchen', 3, 1), note('c'),
    ]);
    expect(tocEntries.map((entry) => entry.notes.map(({ note: listed, blockIndex }) => [listed.id, blockIndex])))
      .toEqual([[['a', 2], ['b', 2]], [['c', 4]]]);
  });
});
