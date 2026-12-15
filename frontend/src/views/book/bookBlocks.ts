// Groups the flat render list into the units Book View windows over. A `same_paragraph` note
// flows inline after its prior, so it shares that prior's block: windowing must never split one
// paragraph across two separately mounted blocks.

import type { RenderItem } from '../../types';

export type BookHeadingItem = Extract<RenderItem, { kind: 'heading' }>;
export type BookNoteItem = Extract<RenderItem, { kind: 'note' }>;

export type BookBlock =
  | { kind: 'heading'; key: string; headingId: string; heading: BookHeadingItem }
  | { kind: 'paragraph'; key: string; notes: BookNoteItem[] };

/** A note listed under its chapter when the reader expands it in the Contents. */
export interface BookTocNote {
  note: BookNoteItem;
  blockIndex: number;
}

export interface BookTocEntry {
  headingId: string;
  level: number;
  /** Nesting under shown ancestor headings (0 for a top-level chapter); drives the indent. */
  depth: number;
  text: string;
  /** Index into `blocks`: the TOC scrolls by index because an off-screen heading is not in the DOM. */
  blockIndex: number;
  /** Notes between this heading and the next one; a subchapter's notes belong to the subchapter. */
  notes: BookTocNote[];
}

export interface BookLayout {
  blocks: BookBlock[];
  tocEntries: BookTocEntry[];
}

function headingIdBase(heading: BookHeadingItem, headingOrdinal: number): string {
  return heading.category
    ? `bv-h-${heading.category.replace(/\s+/g, '-').toLowerCase()}`
    : `bv-h-${headingOrdinal}`;
}

export function groupRenderItemsIntoBlocks(items: RenderItem[]): BookLayout {
  const blocks: BookBlock[] = [];
  const tocEntries: BookTocEntry[] = [];
  // Ids double as React/virtualizer keys, so two headings that slug alike must still differ.
  const usedHeadingIds = new Set<string>();

  for (const item of items) {
    if (item.kind === 'heading') {
      const base = headingIdBase(item, tocEntries.length);
      let headingId = base;
      for (let suffix = 2; usedHeadingIds.has(headingId); suffix++) headingId = `${base}-${suffix}`;
      usedHeadingIds.add(headingId);
      tocEntries.push({ headingId, level: item.level, depth: item.depth, text: item.text, blockIndex: blocks.length, notes: [] });
      blocks.push({ kind: 'heading', key: headingId, headingId, heading: item });
      continue;
    }

    const previousBlock = blocks[blocks.length - 1];
    if (item.join === 'same_paragraph' && previousBlock?.kind === 'paragraph') {
      previousBlock.notes.push(item);
    } else {
      blocks.push({ kind: 'paragraph', key: `note-${item.id}`, notes: [item] });
    }
    tocEntries[tocEntries.length - 1]?.notes.push({ note: item, blockIndex: blocks.length - 1 });
  }

  return { blocks, tocEntries };
}
